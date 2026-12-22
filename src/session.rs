//! Owns the running `sim::game::Game`, seamless clearing progression, and XDG save hooks.

use std::collections::BTreeSet;
use std::hash::{BuildHasher, RandomState};
use std::time::{SystemTime, UNIX_EPOCH};

use bevy::prelude::*;
use sim::arena::WallSeg;
use sim::content::Tag;
use sim::content::WallKind;
use sim::content::{Inlay, ShapeDefinition};
use sim::game::{Event, GUN_CLIP, Game, Input, STEP_HZ};
use sim::modes::{
    ChallengeSeal, GameMode, RunRules, STARTING_SHELL, SealSet, daily_seals, daily_seed,
    daily_shells, utc_date_from_unix_secs,
};
use sim::registry::Catalog;
use sim::worldgen::{self, Archway, ClearingPlan, Loadout};
use sim::{practice, progression, script};

use crate::GameContent;
use crate::persistence::{self, RunSave};
use crate::player::{PlaySettings, ShellStyle};

pub const DEFAULT_SHAPE: &str = "wide_basin";
pub const HUB_SHAPE: &str = "hub";
pub const SANDBOX_SHAPE: &str = "sandbox_room";
/// The seed of demo runs, so their rooms never change.
pub const FIXED_SEED: u64 = 0x11FE_54E1_1500_0001;
/// Distance from an open exit archway that triggers seamless transition.
const ARCH_TRIGGER_RADIUS: f32 = 2.6;
/// Seconds for the soft fade when all shield petals shatter.
pub const RESET_FADE_SECS: f32 = 0.85;
/// Grace lockout before a key press restarts after death (avoids accidental skips).
pub const DEATH_LOCKOUT_SECS: f32 = 0.85;
/// Kinetic intro launch burst duration when starting from the live title courtyard.
pub const LAUNCH_SECS: f32 = 0.55;
/// Visual drop-in landing duration on run start, restart, or entering a chamber.
pub const DROP_IN_SECS: f32 = 0.42;
/// Hades-style chamber transition sweep durations.
pub const EXIT_TRANSITION_SECS: f32 = 0.28;
pub const ENTER_TRANSITION_SECS: f32 = 0.36;
/// Duration of the subtle biome/chamber reveal banner on room entry.
pub const BANNER_SECS: f32 = 2.1;
/// Walking into a courtyard door: the skater is drawn to the middle of it, then into the veil.
pub const GATE_SLIDE_SECS: f32 = 0.32;
pub const GATE_IN_SECS: f32 = 0.95;
/// The iris opening on the other side of a courtyard door.
pub const GATE_OUT_SECS: f32 = 0.55;
/// West of this the skater is inside the Practice Hall.
pub const PRACTICE_HALL_X: f32 = -24.5;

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
    Victory {
        timer: f32,
    },
}

/// Completed run summary queued once for profile stats & leaderboard recording.
#[derive(Debug, Clone)]
pub struct RunRecord {
    pub mode: String,
    pub challenge: String,
    pub score: u64,
    pub depth: u32,
    pub best_combo: u32,
    pub duration_secs: u32,
    pub seed: u64,
    pub shells: Vec<String>,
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
    /// Walking into a courtyard door while the screen irises shut.
    GateIn {
        timer: f32,
    },
    /// The iris opening on the far side. The player already has control.
    GateOut {
        timer: f32,
    },
}

/// Where a courtyard door leads.
#[derive(Debug, Clone)]
pub enum Destination {
    Run(GameMode),
    Resume(Box<RunSave>),
}

/// A courtyard door being walked through.
#[derive(Debug, Clone)]
pub struct GateEntry {
    pub destination: Destination,
    /// Where the skater was when the doorway caught them.
    pub from: Vec2,
    /// The middle of the doorway.
    pub mouth: Vec2,
    /// Unit direction into the door.
    pub inward: Vec2,
}

/// How far into a courtyard door's veil the skater has gone, from 0 to 1, for the view.
pub fn gate_sink(transition: TransitionPhase) -> f32 {
    match transition {
        TransitionPhase::GateIn { timer } => {
            ((timer - GATE_SLIDE_SECS) / (GATE_IN_SECS - GATE_SLIDE_SECS)).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// Endless run metadata persisted across clearings via `persistence::RunSave`.
/// Live state of a Warden chamber's dedicated Trinket Altar.
#[derive(Debug, Clone)]
pub struct AltarState {
    pub pos: Vec2,
    /// Currently resting trinket ID, or empty once taken with no previous trinket to swap back.
    pub mod_id: String,
    /// Seconds until skating over the altar can pick up or swap.
    pub cooldown: f32,
    /// Rises once the Warden chamber is cleared.
    pub raised: bool,
}

#[derive(Debug, Clone)]
pub struct RunState {
    pub seed: u64,
    pub depth: u32,
    pub best_depth: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub best_score: u64,
    pub best_combo: u32,
    /// Active ruleset for the current run (mode, clip growth, combo decay, seals).
    pub rules: RunRules,
    /// Challenge seals currently toggled on the Hub's East braziers.
    pub selected_seals: SealSet,
    /// Active combat clock for timed modes (Blitz, Gauntlet, Daily).
    pub run_time: f64,
    /// Hits taken during the current run (reported for Gauntlet / Victory).
    pub damage_taken: u32,
    /// Queued leaderboard/stats submission drained by `profiles::record_finished_runs`.
    pub pending_record: Option<RunRecord>,
    /// Played at least partly in the shell style on trial, so kept off the leaderboards.
    pub trial: bool,
    pub archways: Vec<Archway>,
    pub altar: Option<AltarState>,
    pub next_replace_slot: usize,
    /// Every shell equipped so far, so the doors can lead with others.
    pub equipped: BTreeSet<String>,
    /// Wardens seen in the current rotation bag (prevents back-to-back repeats).
    pub seen_wardens: Vec<String>,
    /// Most recently fought Warden.
    pub last_warden: Option<String>,
    pub is_warden: bool,
    /// What the room is called, for the banner on the way in.
    pub room_name: String,
    /// This clearing was entered through a Risk door.
    pub risky: bool,
    pub save_enabled: bool,
    pub lost_fade: f32,
    /// Remaining seconds of the visual drop-in landing animation.
    pub drop_in: f32,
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
            rules: RunRules::default(),
            selected_seals: SealSet::NONE,
            run_time: 0.0,
            damage_taken: 0,
            pending_record: None,
            trial: false,
            archways: Vec::new(),
            altar: None,
            next_replace_slot: 0,
            equipped: BTreeSet::new(),
            seen_wardens: Vec::new(),
            last_warden: None,
            is_warden: false,
            room_name: String::new(),
            risky: false,
            save_enabled: true,
            lost_fade: 0.0,
            drop_in: 0.0,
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
    /// Endless progression state (archways, depth, streaks).
    pub run: RunState,
    /// True while standing in the diegetic Hub courtyard.
    hub: bool,
    /// Heavy movable boulders spawned in the Hub courtyard by the `Bowling Alley` seal.
    hub_boulders: Vec<u32>,
    /// The courtyard door being walked through, if any.
    pub gate: Option<GateEntry>,
    /// The Practice Hall's fixtures and shell stands.
    toys: practice::Toys,
    stands: practice::Stands,
    /// In the practice clearing or generated run (not sandbox).
    practice: bool,
    /// True only inside a generated run clearing, so sandbox/practice never touch best score.
    live_run: bool,
    refill: practice::Refill,
    /// Set for a demo: nothing it plays is saved or ranked, whichever door it goes through.
    pub throwaway: bool,
    pub staged_seals: bool,
    pub(crate) stats_start_pending: bool,
    pub(crate) stats_active_tick: bool,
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

    /// A fresh session opened inside the Sanctum Courtyard Hub.
    pub fn new_hub(catalog: &Catalog) -> Option<Self> {
        let shape = catalog.content.shapes.iter().find(|s| s.id == HUB_SHAPE)?;
        let mut game = Game::from_shape(shape);
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        let mut session = Self::around(game);
        session.enter_hub(catalog);
        Some(session)
    }

    pub fn in_hub(&self) -> bool {
        self.hub
    }

    /// True in a generated clearing, the only place play counts for anything.
    pub fn live_run(&self) -> bool {
        self.live_run && !self.hub
    }

    /// Loads the Sanctum Courtyard Hub and resets the skater to the central compass facing North.
    pub fn enter_hub(&mut self, catalog: &Catalog) {
        let Some(shape) = catalog.content.shapes.iter().find(|s| s.id == HUB_SHAPE) else {
            return;
        };
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        game.set_clip_size(progression::ENDLESS_START_CLIP);
        for slot in 0..game.shells.len() {
            game.load_shell(slot, catalog, STARTING_SHELL);
        }
        game.player.pos = Vec2::new(0.0, 2.5);
        game.player.prev_pos = game.player.pos;
        game.player.aim = Vec2::NEG_Y;
        game.player.petals = game.player.max_petals;
        // Practice Post in the South-West corner for testing combos & RB/LB switching.
        game.add_target(Vec2::new(-10.5, 11.2), Vec2::ZERO);
        // Shut until `set_practice_open` says otherwise.
        game.arena.walls.push(WallSeg::new(
            Vec2::new(PRACTICE_HALL_X, 3.0),
            Vec2::new(PRACTICE_HALL_X, 10.0),
            WallKind::Grate,
        ));
        let (toys, stands) = furnish_hall(&mut game, catalog);
        self.toys = toys;
        self.stands = stands;
        self.gate = None;
        self.game = game;
        self.region = 0;
        self.water = ponds(shape);
        self.inlays = shape.inlays.clone();
        self.hub = true;
        self.hub_boulders.clear();
        self.practice = false;
        self.live_run = false;
        self.refill = Default::default();
        self.run.archways.clear();
        self.run.altar = None;
        self.run.is_warden = false;
        self.run.risky = false;
        self.run.room_name = shape.name.clone();
        self.run.lost_fade = 0.0;
        self.run.drop_in = DROP_IN_SECS;
        self.run.phase = RunPhase::Playing;
        self.run.transition = TransitionPhase::None;
        self.run.banner_title = "COURTYARD".into();
        self.run.banner_sub = "WALK THROUGH A DOOR TO PLAY".into();
        self.run.banner_timer = BANNER_SECS;
        self.sync_hub_seals(catalog);
        self.layout += 1;
    }

    /// Opens or shuts the grate across the Practice Hall's doorway. Shutting it on a skater
    /// inside puts them back in the courtyard.
    pub fn set_practice_open(&mut self, open: bool) {
        if !self.hub {
            return;
        }
        let arena = &mut self.game.arena;
        let mut changed = false;
        for wall in &mut arena.walls {
            if wall.kind == WallKind::Grate && wall.alive == open {
                wall.alive = !open;
                changed = true;
            }
        }
        if !changed {
            return;
        }
        arena.version = arena.version.wrapping_add(1);
        let player = &mut self.game.player;
        if !open && player.pos.x < PRACTICE_HALL_X + 1.0 {
            player.pos = Vec2::new(-20.0, 6.5);
            player.prev_pos = player.pos;
            player.vel = Vec2::ZERO;
        }
    }

    /// Stands holding a shell each in the Practice Hall, for the view.
    pub fn shell_stands(&self) -> &[(String, Vec2)] {
        self.stands.spots()
    }

    /// Starts walking through a courtyard door.
    pub fn enter_gate(&mut self, entry: GateEntry) {
        if !self.hub || self.run.transition != TransitionPhase::None {
            return;
        }
        self.gate = Some(entry);
        self.run.transition = TransitionPhase::GateIn { timer: 0.0 };
        self.run.banner_timer = 0.0;
    }

    /// Arrives wherever the door being walked through leads, with the iris about to open.
    fn pass_gate(&mut self, catalog: &Catalog) {
        let Some(entry) = self.gate.take() else {
            self.run.transition = TransitionPhase::None;
            return;
        };
        match entry.destination {
            Destination::Run(mode) => self.start_mode_run(mode, catalog),
            Destination::Resume(save) => {
                if !self.resume_saved_run(*save, catalog) {
                    // The save names content that is gone: step back out of the door.
                    let player = &mut self.game.player;
                    player.pos = entry.mouth - entry.inward * 3.0;
                    player.prev_pos = player.pos;
                }
            }
        }
        self.run.transition = TransitionPhase::GateOut { timer: 0.0 };
        self.run.drop_in = DROP_IN_SECS;
    }

    /// Applies the currently selected Challenge Seals live inside the Sanctum Courtyard Hub
    /// so players can test clip size, petals, ricochet rules, shock, and boulders right away.
    pub fn sync_hub_seals(&mut self, catalog: &Catalog) {
        if !self.hub {
            return;
        }
        let seals = self.run.selected_seals;
        let rules = RunRules::for_mode(GameMode::Endless, seals);
        self.game.tunables.ricochet_only = rules.ricochet_only;
        self.game.tunables.force_conductive = rules.all_conductive;
        self.game.tunables.score_percent = seals.score_percent();
        self.game.world.seals = seals;

        let target_clip = rules.clip_size(0);
        let old_clip = self.game.shells.len();
        if old_clip != target_clip {
            self.game.set_clip_size(target_clip);
            for slot in old_clip..target_clip {
                self.game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }
        if rules.pure_kinetic {
            for slot in 0..self.game.shells.len() {
                self.game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }

        self.game.player.max_petals = rules.max_petals;
        self.game.player.petals = rules.max_petals;

        let want_boulders = seals.has(ChallengeSeal::BowlingAlley);
        if want_boulders && self.hub_boulders.is_empty() {
            let boulder_id = catalog
                .content
                .hazards
                .iter()
                .find(|h| h.tags.contains(&Tag::Heavy) && h.tags.contains(&Tag::Movable))
                .map(|h| h.id.as_str());
            if let Some(id) = boulder_id {
                for pos in [Vec2::new(-7.4, 8.6), Vec2::new(-13.4, 8.2)] {
                    if let Some(uid) = self.game.spawn_entity(catalog, id, pos, Vec2::Y) {
                        self.hub_boulders.push(uid);
                    }
                }
            }
        } else if !want_boulders && !self.hub_boulders.is_empty() {
            self.game
                .world
                .entities
                .retain(|e| !self.hub_boulders.contains(&e.body.uid));
            self.hub_boulders.clear();
        }
    }

    /// Starts a fresh run in the requested `GameMode` using the Hub's active `selected_seals`.
    /// The Daily sets its own challenges and shells instead.
    pub fn start_mode_run(&mut self, mode: GameMode, catalog: &Catalog) {
        let Some(shape) = catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == DEFAULT_SHAPE)
        else {
            return;
        };
        let daily = mode == GameMode::Daily;
        let seed = if daily { today() } else { random_seed() };
        let seals = if daily {
            daily_seals(seed)
        } else {
            self.run.selected_seals
        };
        let rules = RunRules::for_mode(mode, seals);
        let picked: Vec<String> = if daily {
            daily_shells(seed, catalog)
        } else if rules.locked_loadout && !rules.pure_kinetic {
            self.game.kits.iter().map(|k| k.id.to_string()).collect()
        } else {
            Vec::new()
        };
        let mut game = Game::from_shape(shape);
        game.tunables = self.game.tunables;
        game.tunables.combo_decay_secs = rules.combo_decay_secs;
        game.tunables.ricochet_only = rules.ricochet_only;
        game.tunables.force_conductive = rules.all_conductive;
        game.tunables.score_percent = rules.seals.score_percent();
        game.world.seals = rules.seals;
        game.best_combo = self.run.best_combo;
        game.player.max_petals = rules.max_petals;
        game.player.petals = rules.max_petals;
        game.set_clip_size(rules.clip_size(0));
        for slot in 0..game.shells.len() {
            let id = picked.get(slot).map_or(STARTING_SHELL, String::as_str);
            if !game.load_shell(slot, catalog, id) {
                game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }
        self.game = game;
        self.run.rules = rules;
        self.run.seed = seed;
        self.run.save_enabled = rules.saves_progress;
        self.run.run_time = 0.0;
        self.run.damage_taken = 0;
        self.run.pending_record = None;
        self.run.trial = false;
        self.run.streak = 0;
        self.run.next_replace_slot = 0;
        self.run.equipped.clear();
        self.run.seen_wardens.clear();
        self.run.last_warden = None;
        self.run.lost_fade = 0.0;
        self.run.drop_in = DROP_IN_SECS;
        self.run.phase = RunPhase::Playing;
        self.run.transition = TransitionPhase::None;
        self.hub = false;
        self.gate = None;
        self.open_first_clearing(catalog);
        self.show_chamber_banner(catalog);
        if rules.saves_progress {
            self.save_run();
        }
    }

    fn queue_run_record(&mut self, victory: bool) {
        if self.throwaway
            || self.run.trial
            || !self.live_run
            || self.hub
            || self.run.pending_record.is_some()
        {
            return;
        }
        self.run.pending_record = Some(RunRecord {
            mode: self.run.rules.mode.id().to_owned(),
            challenge: self.run.rules.challenge_key(),
            score: self.game.score,
            depth: self.run.depth + u32::from(victory),
            best_combo: self.game.best_combo.max(self.run.best_combo),
            duration_secs: self.run.run_time.round() as u32,
            seed: self.run.seed,
            shells: self.game.kits.iter().map(|k| k.id.to_string()).collect(),
        });
    }

    fn check_run_loss(&mut self, events: &[Event], dt: f32, is_demo: bool) -> bool {
        if !events.contains(&Event::RunLost) {
            return false;
        }
        self.run.lost_fade = dt.max(0.01);
        self.run.phase = RunPhase::Dying { timer: 0.0 };
        self.run.transition = TransitionPhase::None;
        if !is_demo {
            self.queue_run_record(false);
        }
        true
    }

    /// Replaces the current session state with a resumed saved run (used by the Hub Resume gate).
    pub fn resume_saved_run(&mut self, save: RunSave, catalog: &Catalog) -> bool {
        let Some(resumed) = Self::resume(save, catalog) else {
            return false;
        };
        let keep_tunables = self.game.tunables;
        let next_layout = self.layout + 1;
        let throwaway = self.throwaway;
        *self = resumed;
        self.throwaway = throwaway;
        self.game.tunables = keep_tunables;
        // A saved run has no seals, whichever are lit in the courtyard.
        self.game.tunables.ricochet_only = self.run.rules.ricochet_only;
        self.game.tunables.force_conductive = self.run.rules.all_conductive;
        self.game.tunables.score_percent = self.run.rules.seals.score_percent();
        self.game.world.seals = self.run.rules.seals;
        self.layout = next_layout;
        true
    }

    /// Puts the run straight into a chamber, so that the demo flags can show any of them.
    /// Names a room to have that one, whatever the generator would have picked.
    pub fn jump(&mut self, catalog: &Catalog, region: usize, depth: u32, room: Option<&str>) {
        self.set_clip_size(self.run.rules.clip_size(depth), catalog);
        let loadout = self.loadout();
        let region = region % catalog.content.regions.len();
        let plan = worldgen::generate_with_rules(
            catalog,
            self.run.seed,
            region,
            depth,
            false,
            &loadout,
            room,
            &self.run.rules,
        );
        self.run.risky = self.run.rules.force_risk;
        self.apply_plan(plan, catalog);
        self.show_chamber_banner(catalog);
    }

    /// Generates depth 0 of the run and moves the current loadout into it.
    fn open_first_clearing(&mut self, catalog: &Catalog) {
        self.stats_start_pending = true;
        let loadout = self.loadout();
        let rules = self.run.rules;
        let plan = worldgen::generate_with_rules(
            catalog,
            self.run.seed,
            0,
            0,
            false,
            &loadout,
            None,
            &rules,
        );
        self.run.risky = rules.force_risk;
        self.apply_plan(plan, catalog);
    }

    /// What the next doors should steer away from. Also notes the clip as equipped.
    fn loadout(&mut self) -> Loadout {
        let held: BTreeSet<String> = self.game.kits.iter().map(|k| k.id.to_string()).collect();
        self.run.equipped.extend(held.iter().cloned());
        Loadout {
            equipped: self.run.equipped.clone(),
            held,
            held_mod: self.game.mods.first().map(|k| k.id.to_string()),
            seen_wardens: self.run.seen_wardens.clone(),
            last_warden: self.run.last_warden.clone(),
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
            held_mod: save.mods.last().cloned(),
            seen_wardens: save.seen_wardens.clone(),
            last_warden: save.last_warden.clone(),
        };
        let plan = worldgen::generate(catalog, save.seed, region, save.depth, save.risky, &loadout);
        let mut game = Game::from_shape(&plan.room);
        game.set_clip_size(clip_size);
        for (slot, id) in held.into_iter().enumerate() {
            if !game.load_shell(slot, catalog, id) {
                game.load_shell(slot, catalog, STARTING_SHELL);
            }
        }
        if let Some(mod_id) = save.mods.last() {
            game.set_mod(catalog, mod_id);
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
        session.live_run = true;
        session.run = RunState {
            seed: save.seed,
            depth: save.depth,
            best_depth: save.best_depth.max(save.depth),
            streak: save.streak,
            best_streak: save.best_streak.max(save.streak),
            best_score: save.best_score.max(save.score),
            best_combo: save.best_combo,
            rules: RunRules::default(),
            selected_seals: SealSet::NONE,
            run_time: save.played_millis as f64 / 1000.0,
            damage_taken: save.damage_taken,
            pending_record: None,
            trial: false,
            archways: plan.archways,
            altar: None,
            next_replace_slot: save.next_replace,
            equipped,
            seen_wardens: save.seen_wardens,
            last_warden: save.last_warden,
            is_warden: plan.is_warden,
            room_name: plan.room.name,
            risky: save.risky,
            save_enabled: true,
            lost_fade: 0.0,
            drop_in: DROP_IN_SECS,
            phase: RunPhase::Playing,
            transition: TransitionPhase::None,
            banner_title: String::new(),
            banner_sub: String::new(),
            banner_timer: 0.0,
        };
        session.show_chamber_banner(catalog);
        Some(session)
    }

    /// Tells one chamber of one run from another, for picking a line to say about it.
    pub fn moment(&self) -> u64 {
        self.run.seed.wrapping_add(u64::from(self.run.depth) * 7919)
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
            if let Some(total) = self.run.rules.max_chambers {
                format!("BOSS {} OF {}", self.run.depth + 1, total)
            } else {
                format!("BOSS FIGHT · {}", crate::quips::boss(self.moment()))
            }
        } else if let Some(total) = self.run.rules.max_chambers {
            format!("CHAMBER {} OF {}", self.run.depth + 1, total)
        } else {
            format!("CHAMBER {}", self.run.depth + 1)
        };
        let room = self.run.room_name.to_uppercase();
        let mode_prefix = if self.run.rules.mode != GameMode::Endless {
            format!("{} · ", self.run.rules.mode.short_label())
        } else {
            String::new()
        };
        self.run.banner_sub = if room.is_empty() {
            format!("{mode_prefix}{chamber}")
        } else {
            format!("{mode_prefix}{chamber} · {room}")
        };
        self.run.banner_timer = BANNER_SECS;
    }

    fn apply_plan(&mut self, plan: ClearingPlan, catalog: &Catalog) {
        let mut game = Game::from_shape(&plan.room);
        game.tunables = self.game.tunables;
        game.tunables.combo_decay_secs = self.run.rules.combo_decay_secs;
        game.tunables.ricochet_only = self.run.rules.ricochet_only;
        game.tunables.force_conductive = self.run.rules.all_conductive;
        game.tunables.score_percent = self.run.rules.seals.score_percent();
        game.world.seals = self.run.rules.seals;
        game.player.max_petals = self.run.rules.max_petals;
        game.player.petals = self.game.player.petals.clamp(1, game.player.max_petals);
        game.score = self.game.score;
        game.combo = self.game.combo;
        game.best_combo = self.game.best_combo;
        game.combo_timer = self.game.combo_timer;
        game.last_score_gain = self.game.last_score_gain;
        game.last_score_age = self.game.last_score_age;
        game.set_clip_size(self.game.shells.len());
        game.primed = self.game.primed.min(game.shells.len().saturating_sub(1));
        game.opener = self.game.opener.min(game.shells.len().saturating_sub(1));
        for (slot, kit) in self.game.kits.iter().enumerate() {
            game.load_shell(slot, catalog, &kit.id);
        }
        for kit in &self.game.mods {
            game.add_mod(catalog, &kit.id);
        }
        worldgen::populate(&mut game, catalog, &plan);
        if let Some(warden_id) = &plan.warden {
            let pool_len = catalog
                .content
                .regions
                .get(plan.region)
                .map_or(0, |r| r.pools.wardens.len());
            if pool_len > 0 && self.run.seen_wardens.len() >= pool_len {
                self.run.seen_wardens.clear();
            }
            if !self.run.seen_wardens.contains(warden_id) {
                self.run.seen_wardens.push(warden_id.clone());
            }
            self.run.last_warden = Some(warden_id.clone());
        }
        self.game = game;
        self.region = plan.region;
        self.water = ponds(&plan.room);
        self.inlays = plan.room.inlays.clone();
        self.hub = false;
        self.hub_boulders.clear();
        self.practice = false;
        self.live_run = true;
        self.refill = Default::default();
        self.run.depth = plan.depth;
        self.run.best_depth = self.run.best_depth.max(plan.depth);
        self.run.archways = plan.archways;
        self.run.altar = plan.altar.map(|a| AltarState {
            pos: a.pos,
            mod_id: a.id,
            cooldown: 0.75,
            raised: false,
        });
        self.run.is_warden = plan.is_warden;
        self.run.room_name = plan.room.name;
        self.layout += 1;
    }

    /// Takes an archway's reward on the way to `next_depth`, growing the clip if that depth
    /// earns a shell. Frame Mod doors install the mod; shell doors fill a new slot or replace
    /// the currently primed slot (selected via `RB`/`LB`) unless `locked_loadout` is active.
    fn equip_reward(&mut self, id: &str, is_mod: bool, next_depth: u32, catalog: &Catalog) {
        if id.is_empty() {
            if !is_mod {
                self.set_clip_size(self.run.rules.clip_size(next_depth), catalog);
            }
            return;
        }
        if is_mod {
            if !self.run.rules.pure_kinetic && self.game.set_mod(catalog, id) {
                self.run.equipped.insert(id.to_owned());
            }
            return;
        }
        let held = self.game.shells.len();
        self.set_clip_size(self.run.rules.clip_size(next_depth), catalog);
        let clip = self.game.shells.len();
        if self.run.rules.pure_kinetic {
            return;
        }
        if clip > held {
            self.game.load_shell(held, catalog, id);
            return;
        }
        if self.run.rules.locked_loadout {
            return;
        }
        let slot = self.game.primed % clip;
        self.run.next_replace_slot = (slot + 1) % clip;
        self.game.load_shell(slot, catalog, id);
    }

    fn save_run(&self) {
        if self.throwaway || !self.run.save_enabled || self.run.is_warden {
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
            played_millis: (self.run.run_time * 1000.0).round() as u64,
            damage_taken: self.run.damage_taken,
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
            seen_wardens: self.run.seen_wardens.clone(),
            last_warden: self.run.last_warden.clone(),
        }
    }

    /// Changes the clip size; a new slot gets the starting shell.
    pub fn set_clip_size(&mut self, size: usize, catalog: &Catalog) {
        let size = if self.game.tunables.gunplay {
            size.max(GUN_CLIP)
        } else {
            size
        };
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
            hub: false,
            hub_boulders: Vec::new(),
            gate: None,
            toys: Default::default(),
            stands: Default::default(),
            practice: false,
            live_run: false,
            refill: Default::default(),
            throwaway: false,
            staged_seals: false,
            stats_start_pending: false,
            stats_active_tick: false,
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
        self.hub = false;
        self.hub_boulders.clear();
        self.live_run = false;
        self.run.archways.clear();
        self.run.altar = None;
        self.run.is_warden = false;
        self.layout += 1;
    }

    /// Removes everything from the clearing.
    pub fn clear(&mut self) {
        self.game.world.clear();
        self.hub = false;
        self.hub_boulders.clear();
        self.live_run = false;
        self.refill = Default::default();
        self.run.archways.clear();
        self.run.altar = None;
        self.run.is_warden = false;
        self.layout += 1;
    }

    pub fn reset_run(&mut self, catalog: &Catalog) {
        let mode = self.run.rules.mode;
        self.start_mode_run(mode, catalog);
    }

    fn transition_via(&mut self, index: usize, catalog: &Catalog) {
        let Some(arch) = self.run.archways.get(index).cloned() else {
            return;
        };
        self.equip_reward(&arch.shell, arch.is_mod, arch.next_depth, catalog);
        self.run.streak += 1;
        self.run.best_streak = self.run.best_streak.max(self.run.streak);
        let loadout = self.loadout();
        let rules = self.run.rules;
        let plan = worldgen::generate_with_rules(
            catalog,
            self.run.seed,
            arch.next_region,
            arch.next_depth,
            arch.risky,
            &loadout,
            None,
            &rules,
        );
        self.run.risky = arch.risky;
        self.apply_plan(plan, catalog);
        self.show_chamber_banner(catalog);
        if rules.saves_progress {
            self.save_run();
        }
    }

    fn check_altar(&mut self, dt: f32, catalog: &Catalog, events: &mut Vec<Event>) {
        let cleared = self.game.world.cleared;
        let Some(altar) = self.run.altar.as_mut() else {
            return;
        };
        if !cleared || self.run.transition != TransitionPhase::None {
            return;
        }
        if !altar.raised {
            altar.raised = true;
            altar.cooldown = 0.75;
            return;
        }
        altar.cooldown = (altar.cooldown - dt).max(0.0);
        if altar.mod_id.is_empty() || altar.cooldown > 0.0 {
            return;
        }
        let reach = sim::tuning::player::RADIUS + 1.05;
        if self.game.player.pos.distance_squared(altar.pos) > reach * reach {
            return;
        }
        let prev = self.game.mods.first().map(|k| k.id.to_string());
        let picked = altar.mod_id.clone();
        let pos = altar.pos;
        if self.game.set_mod(catalog, &picked) {
            self.run.equipped.insert(picked);
            if let Some(altar) = self.run.altar.as_mut() {
                if let Some(old) = prev {
                    altar.mod_id = old;
                    altar.cooldown = 1.1;
                } else {
                    altar.mod_id.clear();
                }
            }
            events.push(Event::Collected { pos, trinket: true });
        }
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

    /// Nothing in the courtyard or its hall can hurt for good, and the hall keeps itself
    /// stocked.
    fn tend_hub(&mut self, dt: f32, catalog: &Catalog, events: &mut Vec<Event>) {
        events.retain(|e| !matches!(e, Event::RunLost | Event::PetalLost { .. }));
        self.game.player.petals = self.game.player.max_petals;
        self.toys.step(&mut self.game, catalog, dt);
        if self.run.selected_seals.has(ChallengeSeal::PureKinetic) {
            return;
        }
        let Some((slot, id)) = self.stands.step(&mut self.game, catalog) else {
            return;
        };
        let name = catalog
            .content
            .shells
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.to_uppercase());
        self.run.banner_title = name.unwrap_or_default();
        self.run.banner_sub = "SELECTED".into();
        self.run.banner_timer = BANNER_SECS * 0.6;
        events.push(Event::ShellSelected { slot });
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

/// The seed everyone shares until midnight UTC.
pub fn today() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = utc_date_from_unix_secs(secs);
    daily_seed(y, m, d)
}

/// A new seed on every call, from the randomness the standard library keys its hashers with.
pub fn random_seed() -> u64 {
    RandomState::new().hash_one(0u8)
}

/// Puts out the Practice Hall: targets, one of the things that hit back, and a stand for every
/// shell.
fn furnish_hall(game: &mut Game, catalog: &Catalog) -> (practice::Toys, practice::Stands) {
    for (at, sway) in [
        (Vec2::new(-41.0, 5.0), Vec2::ZERO),
        (Vec2::new(-50.0, -1.0), Vec2::ZERO),
        (Vec2::new(-50.0, 11.0), Vec2::ZERO),
        (Vec2::new(-44.0, 12.5), Vec2::ZERO),
        (Vec2::new(-33.0, 11.0), Vec2::new(0.0, 3.2)),
        (Vec2::new(-43.0, -3.0), Vec2::new(3.5, 0.0)),
    ] {
        game.add_target(at, sway);
    }
    let toys = practice::Toys::place(
        game,
        catalog,
        &[
            ("stone_boulder", Vec2::new(-32.0, -2.0), Vec2::Y),
            ("amber_crystal", Vec2::new(-55.0, -2.0), Vec2::Y),
            ("amber_crystal", Vec2::new(-55.0, 11.0), Vec2::Y),
            ("prism_mirror", Vec2::new(-55.0, 4.5), Vec2::X),
            ("thermal_vent", Vec2::new(-30.5, 14.0), Vec2::NEG_X),
        ],
    );
    // The starting shell first, then the rest as the catalog has them.
    let mut shells: Vec<&str> = catalog
        .content
        .shells
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    shells.sort_by_key(|&id| id != STARTING_SHELL);
    let spots = [
        Vec2::new(-52.0, -7.0),
        Vec2::new(-46.0, -7.0),
        Vec2::new(-40.0, -7.0),
        Vec2::new(-34.0, -7.0),
        Vec2::new(-49.0, 15.0),
        Vec2::new(-43.0, 15.0),
        Vec2::new(-37.0, 15.0),
    ];
    let stands = shells
        .into_iter()
        .zip(spots)
        .map(|(id, at)| (id.to_owned(), at))
        .collect();
    (toys, practice::Stands::new(stands))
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
        self.0.cycle = 0;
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
        .add_systems(PreUpdate, (set_game_speed, set_shell_style))
        .add_systems(FixedUpdate, step);
}

/// Plays in whichever shell style the menu says, from the next step on.
fn set_shell_style(
    play: Option<Res<PlaySettings>>,
    content: Option<Res<GameContent>>,
    mut session: ResMut<Session>,
) {
    let play = play.map(|p| *p).unwrap_or_default();
    let trial = play.style != ShellStyle::Classic;
    let gunplay = play.style == ShellStyle::Gunplay;
    let mut wanted = session.game.tunables;
    wanted.gunplay = gunplay;
    wanted.fresh_shells = play.fresh_shells;
    wanted.up_close = trial;
    wanted.speed_scale = play.speed();
    if session.game.tunables != wanted {
        let was = std::mem::replace(&mut session.game.tunables, wanted);
        if was.gunplay != gunplay {
            session.game.reload = None;
        }
    }
    // Every room starts from the run's own clip, so this looks each time.
    if let Some(content) = content
        && gunplay
        && session.game.shells.len() < GUN_CLIP
    {
        session.set_clip_size(GUN_CLIP, &content.0);
    }
    if trial && session.live_run && !session.run.trial {
        session.run.trial = true;
    }
}

/// Time multiplier applied to gameplay, animations, and fixed-step accumulation during a run.
pub(crate) fn game_speed(session: &Session) -> f32 {
    let tier = if !session.hub && matches!(session.run.phase, RunPhase::Playing) {
        session.run.rules.seals.tier(ChallengeSeal::GameSpeed)
    } else {
        0
    };
    1.0 + 0.25 * f32::from(tier)
}

fn set_game_speed(
    session: Res<Session>,
    hitstop: Option<Res<crate::vfx::Hitstop>>,
    mut virt: ResMut<Time<Virtual>>,
) {
    if hitstop.is_some_and(|h| h.active) {
        return;
    }
    let speed = game_speed(&session);
    if (virt.relative_speed() - speed).abs() > f32::EPSILON {
        virt.set_relative_speed(speed);
    }
}

pub(crate) fn step(
    time: Res<Time>,
    content: Res<GameContent>,
    mut session: ResMut<Session>,
    mut intent: ResMut<Intent>,
    demo: Option<ResMut<Demo>>,
    mut out: MessageWriter<SimEvent>,
    mut events: Local<Vec<Event>>,
) {
    session.stats_active_tick = false;
    let dt = (1.0 / STEP_HZ) as f32;
    if session.run.banner_timer > 0.0 {
        session.run.banner_timer = (session.run.banner_timer - dt).max(0.0);
    }
    if session.run.drop_in > 0.0 {
        session.run.drop_in = (session.run.drop_in - dt).max(0.0);
    }

    match session.run.phase {
        RunPhase::Title { clock } => {
            // Live animated title vista: skater gracefully carves a centered figure-8 loop
            // inside the open courtyard without drifting into any wall.
            let next_c = clock + dt;
            session.run.phase = RunPhase::Title { clock: next_c };
            let target = Vec2::new(
                (next_c * 0.65).sin() * 6.2,
                0.8 + (next_c * 1.3).sin() * 2.4,
            );
            let game = &mut session.game;
            let to_target = target - game.player.pos;
            let move_dir = (to_target * 0.9).clamp_length_max(0.75);
            let aim = if to_target.length_squared() > 0.04 {
                Some(to_target.normalize())
            } else {
                Some(Vec2::NEG_Y)
            };
            game.player.step(dt, move_dir, &game.arena);
            if let Some(a) = aim {
                game.player.aim = a;
            }
            game.time += dt;
            intent.take();
            return;
        }
        RunPhase::Launching { timer } => {
            if timer == 0.0 {
                session.run.drop_in = DROP_IN_SECS;
            }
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
        RunPhase::Victory { timer } => {
            let next_t = timer + dt;
            session.run.phase = RunPhase::Victory { timer: next_t };
            intent.take();
            return;
        }
        RunPhase::Playing => {}
    }

    let is_demo = demo.is_some();
    // Hades-style seamless exit sweep -> chamber swap -> entrance glide.
    match session.run.transition {
        TransitionPhase::Exiting { arch_index, timer } => {
            session.game.combo_frozen = true;
            let next_t = timer + dt;
            // Glide softly north into the archway as the wipe closes.
            let glide = Input {
                move_dir: Vec2::NEG_Y * 0.72,
                ..Input::default()
            };
            session.game.step(&glide, dt, &mut events);
            let lost = session.check_run_loss(&events, dt, is_demo);
            out.write_batch(events.drain(..).map(SimEvent));
            intent.take();
            if lost {
                return;
            }
            if next_t >= EXIT_TRANSITION_SECS {
                session.transition_via(arch_index, &content.0);
                session.run.transition = TransitionPhase::Entering { timer: 0.0 };
                session.run.drop_in = DROP_IN_SECS;
            } else {
                session.run.transition = TransitionPhase::Exiting {
                    arch_index,
                    timer: next_t,
                };
            }
            return;
        }
        TransitionPhase::Entering { timer } => {
            session.game.combo_frozen = true;
            let next_t = timer + dt;
            // Skate briskly forward through the south entrance archway as the curtain opens.
            if next_t >= ENTER_TRANSITION_SECS {
                session.run.transition = TransitionPhase::None;
                session.game.combo_frozen = false;
            } else {
                session.run.transition = TransitionPhase::Entering { timer: next_t };
            }
            let input = Input {
                move_dir: Vec2::NEG_Y * 0.55,
                ..Input::default()
            };
            session.game.step(&input, dt, &mut events);
            session.check_run_loss(&events, dt, is_demo);
            out.write_batch(events.drain(..).map(SimEvent));
            intent.take();
            return;
        }
        TransitionPhase::GateIn { timer } => {
            let next_t = timer + dt;
            intent.take();
            // The courtyard carries on; only the skater is taken out of the player's hands.
            let before = session.game.player.pos;
            session.game.step(&Input::default(), dt, &mut events);
            events.retain(|e| !matches!(e, Event::RunLost));
            out.write_batch(events.drain(..).map(SimEvent));
            if let Some(gate) = session.gate.clone() {
                let t = (next_t / GATE_SLIDE_SECS).clamp(0.0, 1.0);
                let ease = t * t * (3.0 - 2.0 * t);
                let player = &mut session.game.player;
                player.prev_pos = before;
                player.pos = gate.from.lerp(gate.mouth, ease);
                player.vel = Vec2::ZERO;
                player.aim = gate.inward;
            }
            if next_t >= GATE_IN_SECS {
                session.pass_gate(&content.0);
            } else {
                session.run.transition = TransitionPhase::GateIn { timer: next_t };
            }
            return;
        }
        TransitionPhase::GateOut { timer } => {
            let next_t = timer + dt;
            session.run.transition = if next_t >= GATE_OUT_SECS {
                TransitionPhase::None
            } else {
                TransitionPhase::GateOut { timer: next_t }
            };
        }
        TransitionPhase::None => {
            session.game.combo_frozen = false;
        }
    }

    let input = match demo {
        Some(mut demo) => {
            demo.0 += 1;
            script::input(&session.game, demo.0 - 1)
        }
        None => intent.take(),
    };
    session.game.step(&input, dt, &mut events);
    if session.hub {
        session.tend_hub(dt, &content.0, &mut events);
    }
    if session.live_run && !session.hub {
        session.stats_active_tick = true;
        session.run.run_time += time.delta_secs_f64() / f64::from(game_speed(&session));
        let hits = events
            .iter()
            .filter(|e| matches!(e, Event::PlayerHit { .. }))
            .count() as u32;
        session.run.damage_taken += hits;
        session.run.best_score = session.run.best_score.max(session.game.score);
        session.run.best_combo = session.run.best_combo.max(session.game.best_combo);
    }
    if session.check_run_loss(&events, dt, is_demo) {
        out.write_batch(events.drain(..).map(SimEvent));
        return;
    }
    let cleared = events.contains(&Event::RoomCleared);
    if cleared && !session.hub {
        if session.live_run && session.run.rules.is_finale_depth(session.run.depth) {
            session.run.phase = RunPhase::Victory { timer: 0.0 };
            session.run.banner_title = "RUN COMPLETE".into();
            session.run.banner_sub = session.run.rules.mode.label().into();
            session.run.banner_timer = BANNER_SECS;
            if !is_demo {
                session.queue_run_record(true);
            }
        } else {
            session.run.banner_title = crate::quips::cleared(session.moment()).into();
            let has_altar = session
                .run
                .altar
                .as_ref()
                .is_some_and(|a| !a.mod_id.is_empty());
            session.run.banner_sub = if has_altar {
                "TRINKET ALTAR · PICK A DOOR".into()
            } else if session.run.archways.is_empty() {
                "YOU SKATE FASTER".into()
            } else {
                "PICK A DOOR · YOU SKATE FASTER".into()
            };
            session.run.banner_timer = BANNER_SECS;
        }
    }
    if !session.hub {
        session.refill(dt, cleared, &content.0);
        session.check_altar(dt, &content.0, &mut events);
        session.check_archways();
    }
    out.write_batch(events.drain(..).map(SimEvent));
}

#[cfg(test)]
mod tests {
    use std::path::Path;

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
    fn game_speed_scales_virtual_time_and_player_motion_without_clobbering_hitstop() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::time::run_fixed_main_schedule;

        let mut world = bevy::ecs::world::World::new();
        let mut session = fresh(&catalog());
        session.run.phase = RunPhase::Playing;
        session.run.rules =
            RunRules::for_mode(GameMode::Endless, SealSet::single(ChallengeSeal::GameSpeed));
        world.insert_resource(session);
        world.insert_resource(Time::<Virtual>::default());
        world.run_system_once(set_game_speed).unwrap();
        assert_eq!(world.resource::<Time<Virtual>>().relative_speed(), 1.25);

        world.resource_mut::<Session>().run.rules.seals = SealSet::from_key("GY");
        world.run_system_once(set_game_speed).unwrap();
        assert_eq!(world.resource::<Time<Virtual>>().relative_speed(), 1.75);

        // Hitstop owns relative_speed while active.
        world.insert_resource(crate::vfx::Hitstop::default());
        world.resource_mut::<crate::vfx::Hitstop>().active = true;
        world
            .resource_mut::<Time<Virtual>>()
            .set_relative_speed(0.05);
        world.run_system_once(set_game_speed).unwrap();
        assert_eq!(world.resource::<Time<Virtual>>().relative_speed(), 0.05);

        // Leaving a run restores normal speed once hitstop is done.
        world.resource_mut::<crate::vfx::Hitstop>().active = false;
        world.resource_mut::<Session>().hub = true;
        world.run_system_once(set_game_speed).unwrap();
        assert_eq!(world.resource::<Time<Virtual>>().relative_speed(), 1.0);

        // Verify Bevy's virtual time + fixed-step schedule move the player 1.75x as far in equal real time.
        let travel = |seals: SealSet| {
            let mut app = App::new();
            let mut s = fresh(&catalog());
            s.hub = false;
            s.run.phase = RunPhase::Playing;
            s.run.rules = RunRules::for_mode(GameMode::Endless, seals);
            s.game.player.vel = Vec2::X * 11.0;
            let start = s.game.player.pos;
            app.insert_resource(GameContent(catalog()));
            app.insert_resource(s);
            app.init_resource::<Time<Real>>();
            app.insert_resource(Time::<Virtual>::default());
            app.insert_resource(Time::<Fixed>::from_hz(STEP_HZ));
            app.init_resource::<Time<()>>();
            app.init_resource::<Intent>();
            app.add_message::<SimEvent>();
            app.add_systems(PreUpdate, set_game_speed);
            app.add_systems(FixedUpdate, step);
            app.world_mut().run_system_once(set_game_speed).unwrap();
            app.world_mut().resource_mut::<Intent>().0.move_dir = Vec2::X;
            for _ in 0..10 {
                app.world_mut()
                    .resource_mut::<Time<Real>>()
                    .advance_by(std::time::Duration::from_millis(20));
                app.world_mut()
                    .resource_scope(|world, mut virt: Mut<Time<Virtual>>| {
                        let real = *world.resource::<Time<Real>>();
                        let mut current = world.resource_mut::<Time<()>>();
                        bevy::time::update_virtual_time(&mut current, &mut virt, &real);
                    });
                run_fixed_main_schedule(app.world_mut());
            }
            app.world().resource::<Session>().game.player.pos.x - start.x
        };
        let base = travel(SealSet::NONE);
        let fast = travel(SealSet::from_key("GY"));
        assert!(base > 2.0, "base travel was {base}");
        assert!(
            fast > base * 1.70 && fast < base * 1.80,
            "expected ~1.75x player travel, got base={base}, fast={fast}"
        );
    }

    #[test]
    fn all_seals_apply_to_the_run_without_leaking_into_a_resume() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        let save = session.snapshot();
        session.run.selected_seals = SealSet::ALL;
        session.start_mode_run(GameMode::Endless, &catalog);
        assert_eq!(session.game.world.seals, SealSet::ALL);
        assert_eq!(session.game.tunables.score_percent, 255);
        assert!(!session.run.save_enabled);
        session.queue_run_record(false);
        let record = session.run.pending_record.as_ref().unwrap();
        assert_eq!(SealSet::from_key(&record.challenge), SealSet::ALL);
        assert_eq!(record.challenge.len(), 44);

        assert!(session.resume_saved_run(save, &catalog));
        assert_eq!(session.game.world.seals, SealSet::NONE);
        assert_eq!(session.game.tunables.score_percent, 100);
        assert!(session.run.save_enabled);
    }

    #[test]
    fn lethal_catch_during_exit_ends_the_run_before_the_room_swap() {
        use bevy::ecs::system::RunSystemOnce;
        use sim::shell::ShellState;

        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.run.selected_seals = SealSet::from_key("GP+PC");
        session.start_mode_run(GameMode::Endless, &catalog);
        session.run.transition = TransitionPhase::Exiting {
            arch_index: 0,
            timer: EXIT_TRANSITION_SECS,
        };
        session.game.player.invuln = 0.0;
        session.game.world.entities.clear();
        session.game.shells[0].state = ShellState::Caught;
        session.game.shells[0].state_secs = sim::catch::LATE_SECS;
        let layout = session.layout;

        let mut app = App::new();
        app.insert_resource(session)
            .insert_resource(GameContent(catalog))
            .insert_resource(Time::<()>::default())
            .init_resource::<Intent>()
            .add_message::<SimEvent>();
        app.world_mut().run_system_once(step).unwrap();
        let session = app.world().resource::<Session>();
        assert!(matches!(session.run.phase, RunPhase::Dying { .. }));
        assert_eq!(session.run.transition, TransitionPhase::None);
        assert_eq!(session.layout, layout);
        assert_eq!(
            session.run.pending_record.as_ref().unwrap().challenge,
            "GP+PC"
        );
    }

    #[test]
    fn a_run_grows_from_two_shells_to_four_and_starts_over_at_two() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        assert_eq!(session.game.shells.len(), progression::ENDLESS_START_CLIP);

        for depth in 1..=14 {
            session.transition_via(0, &catalog);
            assert_eq!(session.run.depth, depth);
            assert_eq!(
                session.game.shells.len(),
                progression::clip_size(depth),
                "depth {depth}"
            );
        }
        assert_eq!(session.game.shells.len(), progression::ENDLESS_MAX_CLIP);

        session.reset_run(&catalog);
        assert_eq!(session.run.depth, 0);
        assert_eq!(session.game.shells.len(), progression::ENDLESS_START_CLIP);
    }

    #[test]
    fn a_shell_reward_replaces_the_primed_slot_when_clip_is_full() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.game.primed = 1;
        session.equip_reward("heavy_slug", false, 1, &catalog);
        assert_eq!(clip(&session), [STARTING_SHELL, "heavy_slug"]);

        session.game.primed = 0;
        session.equip_reward("prism_shell", false, 2, &catalog);
        assert_eq!(clip(&session), ["prism_shell", "heavy_slug"]);
    }

    #[test]
    fn a_shell_reward_fills_the_new_slot_when_clip_grows() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.equip_reward("heavy_slug", false, 0, &catalog);
        session.game.primed = 1;
        session.equip_reward("prism_shell", false, 0, &catalog);
        // Depth 6 unlocks slot 3, so the reward fills slot 2 without overwriting 0 or 1.
        session.equip_reward("vortex_shell", false, 6, &catalog);
        assert_eq!(
            clip(&session),
            ["heavy_slug", "prism_shell", "vortex_shell"]
        );
    }

    fn offered(session: &Session) -> Vec<String> {
        session
            .run
            .archways
            .iter()
            .map(|a| a.shell.clone())
            .collect()
    }

    #[test]
    fn the_door_out_of_a_warden_gives_the_shell_it_shows() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        while !session.run.is_warden {
            session.transition_via(0, &catalog);
        }
        let shown = session.run.archways[0].shell.clone();
        assert_ne!(shown, STARTING_SHELL);
        // On depth 5 -> 6 the clip grows, so the reward fills the new last slot.
        session.transition_via(0, &catalog);
        assert_eq!(clip(&session).last(), Some(&shown));
    }

    #[test]
    fn doors_lead_with_shells_the_run_has_not_equipped() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        for _ in 0..4 {
            let doors = offered(&session);
            let unique: BTreeSet<&String> = doors.iter().collect();
            assert_eq!(unique.len(), doors.len(), "{doors:?}");
            let fresh_shells = catalog.content.shells.len() - session.run.equipped.len();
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
            played_millis: 12_345,
            damage_taken: 2,
            petals: 3,
            shells: vec!["arc_shell".into(), STARTING_SHELL.into()],
            mods: Vec::new(),
            equipped: tried.map(String::from).to_vec(),
            risky: false,
            next_replace: 0,
            seen_wardens: Vec::new(),
            last_warden: None,
        };
        let session = Session::resume(save, &catalog).expect("resumes");
        assert_eq!(session.snapshot().played_millis, 12_345);
        assert_eq!(session.run.damage_taken, 2);
        assert!(!session.stats_start_pending);
        // Vortex is the one shell this run has never had.
        assert!(offered(&session).contains(&"vortex_shell".to_string()));
        assert_eq!(session.run.equipped.len(), 5);
    }

    fn clip(session: &Session) -> Vec<String> {
        session.game.kits.iter().map(|k| k.id.to_string()).collect()
    }

    #[test]
    fn a_replaced_shell_is_gone_for_good() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.transition_via(0, &catalog);
        session.transition_via(0, &catalog);
        // The third chamber adds no slot, so its reward pushes a shell out.
        session.transition_via(0, &catalog);
        let after = clip(&session);

        // Nothing waits by the entrance to swap it back.
        let entrance = session.game.spawn();
        for step in 0..=20 {
            session.game.player.pos = entrance + Vec2::new(0.0, step as f32 * 0.2);
            session
                .game
                .step(&Input::default(), 1.0 / 120.0, &mut Vec::new());
        }
        assert_eq!(clip(&session), after);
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

    #[test]
    fn hub_loads_courtyard_with_practice_post_and_exits_cleanly_to_run_or_save() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        session.run.save_enabled = false;
        assert!(session.in_hub());
        assert_eq!(session.game.world.bodies().filter(|b| b.foe).count(), 0);
        assert_eq!(session.game.player.aim, Vec2::NEG_Y);
        // The Practice Post and the hall's six dummies.
        let dummies = session
            .game
            .world
            .bodies()
            .filter(|b| &*b.kind == "practice_dummy")
            .count();
        assert_eq!(dummies, 7);
        assert_eq!(session.shell_stands().len(), catalog.content.shells.len());
        assert_eq!(session.shell_stands()[0].0, STARTING_SHELL);

        // Starting a new run leaves the hub cleanly.
        session.start_mode_run(GameMode::Endless, &catalog);
        assert!(!session.in_hub());
        assert_eq!(session.run.depth, 0);

        // Advance once, snapshot, return to hub, then resume via Resume Gate path.
        session.transition_via(0, &catalog);
        let save = session.snapshot();
        session.enter_hub(&catalog);
        assert!(session.in_hub());
        assert!(session.resume_saved_run(save, &catalog));
        assert!(!session.in_hub());
        assert_eq!(session.run.depth, 1);
    }

    #[test]
    fn the_practice_hall_is_walked_into_only_once_it_is_open() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        let walk_west = |session: &mut Session| {
            session.game.player.pos = Vec2::new(-20.0, 6.5);
            session.game.player.vel = Vec2::ZERO;
            let input = Input {
                move_dir: Vec2::NEG_X,
                ..Input::default()
            };
            for _ in 0..240 {
                session.game.step(&input, 1.0 / 120.0, &mut Vec::new());
            }
            session.game.player.pos.x
        };
        let shut = walk_west(&mut session);
        assert!(shut > PRACTICE_HALL_X, "the grate holds: {shut}");

        session.set_practice_open(true);
        let open = walk_west(&mut session);
        assert!(open < PRACTICE_HALL_X - 4.0, "through the door: {open}");
        assert_eq!(session.run.transition, TransitionPhase::None);
        assert!(session.in_hub());

        // Shutting it again never leaves the skater locked in.
        session.set_practice_open(false);
        assert!(session.game.player.pos.x > PRACTICE_HALL_X);
    }

    #[test]
    fn a_courtyard_door_is_walked_through_before_it_leads_anywhere() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        session.run.save_enabled = false;
        let entry = GateEntry {
            destination: Destination::Run(GameMode::Blitz),
            from: Vec2::new(0.6, -13.0),
            mouth: Vec2::new(0.0, -14.2),
            inward: Vec2::NEG_Y,
        };
        session.enter_gate(entry.clone());
        session.enter_gate(entry);
        assert!(session.in_hub());
        assert_eq!(
            session.run.transition,
            TransitionPhase::GateIn { timer: 0.0 }
        );

        session.pass_gate(&catalog);
        assert!(!session.in_hub());
        assert_eq!(session.run.rules.mode, GameMode::Blitz);
        assert_eq!(
            session.run.transition,
            TransitionPhase::GateOut { timer: 0.0 }
        );
        assert!(session.gate.is_none());
    }

    #[test]
    fn a_demo_that_walks_through_a_door_is_still_not_ranked() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        session.throwaway = true;
        session.start_mode_run(GameMode::Endless, &catalog);
        session.queue_run_record(false);
        assert!(session.run.pending_record.is_none());

        let save = session.snapshot();
        assert!(session.resume_saved_run(save, &catalog));
        assert!(session.throwaway);
    }

    #[test]
    fn modes_and_seals_apply_clip_petals_mods_and_daily_seed() {
        let catalog = catalog();
        let mut session = fresh(&catalog);

        session.run.selected_seals = SealSet::single(sim::modes::ChallengeSeal::GlassPetal);
        session.start_mode_run(GameMode::Ascent, &catalog);
        assert_eq!(session.game.shells.len(), 3);
        assert_eq!(session.game.player.max_petals, 1);
        assert_eq!(session.game.player.petals, 1);
        assert!(!session.run.save_enabled);

        session.equip_reward("wide_catch", true, 6, &catalog);
        assert!(
            session
                .game
                .mods
                .iter()
                .any(|m| m.id.as_ref() == "wide_catch")
        );

        session.run.selected_seals = SealSet::NONE;
        session.start_mode_run(GameMode::Daily, &catalog);
        let first_seed = session.run.seed;
        session.start_mode_run(GameMode::Daily, &catalog);
        assert_eq!(session.run.seed, first_seed);
    }

    #[test]
    fn the_daily_sets_its_own_challenges_and_shells() {
        let catalog = catalog();
        let mut session = fresh(&catalog);
        session.run.selected_seals = SealSet::single(ChallengeSeal::OneShell);
        session.start_mode_run(GameMode::Daily, &catalog);
        let held =
            |s: &Session| -> Vec<String> { s.game.kits.iter().map(|k| k.id.to_string()).collect() };
        let (seals, shells) = (session.run.rules.seals, held(&session));
        assert_eq!(seals, daily_seals(session.run.seed));
        assert_eq!(session.game.world.seals, seals);
        assert_eq!(shells, daily_shells(session.run.seed, &catalog));
        // Starting over gives the day's shells back, whatever the doors gave since.
        session.equip_reward(STARTING_SHELL, false, 1, &catalog);
        session.reset_run(&catalog);
        assert_eq!(held(&session), shells);
        // The courtyard's own choice is left as it was, and other modes still use it.
        session.start_mode_run(GameMode::Endless, &catalog);
        assert!(session.run.rules.seals.has(ChallengeSeal::OneShell));
    }

    #[test]
    fn hub_seals_apply_and_revert_live_in_courtyard() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        session.run.save_enabled = false;
        let base_entities = session.game.world.entities.len();
        assert_eq!(session.game.shells.len(), 2);
        assert_eq!(session.game.player.max_petals, 3);

        // Turn on OneShell, GlassPetal, RicochetOnly, Conductive, and BowlingAlley.
        let mut seals = SealSet::NONE;
        for seal in [
            ChallengeSeal::OneShell,
            ChallengeSeal::GlassPetal,
            ChallengeSeal::RicochetOnly,
            ChallengeSeal::Conductive,
            ChallengeSeal::BowlingAlley,
        ] {
            seals.toggle(seal);
        }
        session.run.selected_seals = seals;
        session.sync_hub_seals(&catalog);

        assert_eq!(session.game.shells.len(), 1);
        assert_eq!(session.game.player.max_petals, 1);
        assert_eq!(session.game.player.petals, 1);
        assert!(session.game.tunables.ricochet_only);
        assert!(session.game.tunables.force_conductive);
        assert_eq!(session.game.world.entities.len(), base_entities + 2);

        // Clear seals -> courtyard reverts cleanly without losing the Practice Post.
        session.run.selected_seals = SealSet::NONE;
        session.sync_hub_seals(&catalog);
        assert_eq!(session.game.shells.len(), 2);
        assert_eq!(session.game.player.max_petals, 3);
        assert_eq!(session.game.player.petals, 3);
        assert!(!session.game.tunables.ricochet_only);
        assert!(!session.game.tunables.force_conductive);
        assert_eq!(session.game.world.entities.len(), base_entities);
    }

    #[test]
    fn locked_loadout_carries_practice_shells_into_run_and_restart() {
        let catalog = catalog();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        let picks: Vec<String> = catalog
            .content
            .shells
            .iter()
            .filter(|s| s.id != STARTING_SHELL)
            .take(2)
            .map(|s| s.id.clone())
            .collect();
        assert_eq!(picks.len(), 2);

        // Without LockedLoadout, picked shells reset to STARTING_SHELL on entering a run.
        session.enter_hub(&catalog);
        session.game.load_shell(0, &catalog, &picks[0]);
        session.game.load_shell(1, &catalog, &picks[1]);
        session.start_mode_run(GameMode::Endless, &catalog);
        assert_eq!(session.game.kits[0].id.as_ref(), STARTING_SHELL);
        assert_eq!(session.game.kits[1].id.as_ref(), STARTING_SHELL);

        // With LockedLoadout, Practice Hall picks carry into the run.
        session.enter_hub(&catalog);
        session.run.selected_seals = SealSet::single(ChallengeSeal::LockedLoadout);
        session.sync_hub_seals(&catalog);
        session.game.load_shell(0, &catalog, &picks[0]);
        session.game.load_shell(1, &catalog, &picks[1]);
        session.start_mode_run(GameMode::Endless, &catalog);
        assert_eq!(session.game.kits[0].id.as_ref(), picks[0]);
        assert_eq!(session.game.kits[1].id.as_ref(), picks[1]);

        // Restarting after gaining a slot keeps the starting picked loadout.
        session.set_clip_size(session.game.shells.len() + 1, &catalog);
        session.reset_run(&catalog);
        assert_eq!(session.game.kits[0].id.as_ref(), picks[0]);
        assert_eq!(session.game.kits[1].id.as_ref(), picks[1]);

        // PureKinetic overrides LockedLoadout back to STARTING_SHELL.
        session.enter_hub(&catalog);
        let mut both = SealSet::single(ChallengeSeal::LockedLoadout);
        both.toggle(ChallengeSeal::PureKinetic);
        session.run.selected_seals = both;
        session.sync_hub_seals(&catalog);
        session.game.load_shell(0, &catalog, &picks[0]);
        session.start_mode_run(GameMode::Endless, &catalog);
        assert!(
            session
                .game
                .kits
                .iter()
                .all(|k| k.id.as_ref() == STARTING_SHELL)
        );
    }

    #[test]
    fn trinket_altar_equips_one_and_swaps_like_isaac() {
        let catalog = catalog();
        assert!(catalog.content.mods.len() >= 2);
        let first = catalog.content.mods[0].id.clone();
        let second = catalog.content.mods[1].id.clone();
        let mut session = Session::new_hub(&catalog).expect("hub loads");
        session.hub = false;
        session.game.world.cleared = true;
        session.game.player.pos = Vec2::ZERO;
        session.run.altar = Some(AltarState {
            pos: Vec2::ZERO,
            mod_id: first.clone(),
            cooldown: 0.75,
            raised: false,
        });

        let mut events = Vec::new();
        // First tick raises the altar with a brief settle delay.
        session.check_altar(0.016, &catalog, &mut events);
        assert!(session.run.altar.as_ref().unwrap().raised);
        assert!(session.game.mods.is_empty());

        // After the settle delay, skating onto the altar equips the trinket and empties it.
        session.check_altar(0.8, &catalog, &mut events);
        assert_eq!(session.game.mods.len(), 1);
        assert_eq!(session.game.mods[0].id.as_ref(), first);
        assert!(session.run.altar.as_ref().unwrap().mod_id.is_empty());
        assert!(events.iter().any(|e| matches!(e, Event::Collected { .. })));

        // A second altar swaps: equips the new trinket and leaves the previous one on the altar.
        session.run.altar = Some(AltarState {
            pos: Vec2::ZERO,
            mod_id: second.clone(),
            cooldown: 0.0,
            raised: true,
        });
        session.check_altar(0.016, &catalog, &mut events);
        assert_eq!(session.game.mods.len(), 1);
        assert_eq!(session.game.mods[0].id.as_ref(), second);
        assert_eq!(session.run.altar.as_ref().unwrap().mod_id, first);

        // Cooldown prevents immediate ping-pong swap; once expired, skating back swaps again.
        session.check_altar(0.1, &catalog, &mut events);
        assert_eq!(session.game.mods[0].id.as_ref(), second);
        session.check_altar(1.2, &catalog, &mut events);
        assert_eq!(session.game.mods.len(), 1);
        assert_eq!(session.game.mods[0].id.as_ref(), first);
        assert_eq!(session.run.altar.as_ref().unwrap().mod_id, second);
    }
}
