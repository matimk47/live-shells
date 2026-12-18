//! One clearing in play: the player, their clip and the targets, advanced in fixed steps.

use glam::Vec2;

use crate::aim;
use crate::arena::Arena;
use crate::catch::{CatchWindow, LATE_SECS};
use crate::collision::segment_touches_circle;
use crate::content::ShapeDefinition;
use crate::player::Player;
use crate::shell::{Shell, ShellState, World};
use crate::target::Target;
use crate::tuning::{input as buffer, player, shell};

/// Fixed simulation rate.
pub const STEP_HZ: f64 = 120.0;

/// Speed taken from the skater by each shot.
const RECOIL_SPEED: f32 = 2.5;
/// A skater moving at least this fast, this squarely into a returning shell, catches it
/// perfectly without a tap.
const SKATE_PASS_SPEED: f32 = 0.85 * player::MAX_SPEED;
const SKATE_PASS_ALIGNMENT: f32 = 0.96;

/// Values the sandbox can change live.
#[derive(Debug, Clone, Copy)]
pub struct Tunables {
    pub flight_drag: f32,
    pub recall_end_speed: f32,
    /// Share of the angle to a target that aim assist closes; 0 turns it off.
    pub assist_strength: f32,
}

impl Default for Tunables {
    fn default() -> Self {
        Self {
            flight_drag: 0.9,
            recall_end_speed: shell::RECALL_END_SPEED,
            assist_strength: 0.5,
        }
    }
}

/// One step's worth of player intent. `fire`, `recall_released` and `dash` are edges.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    pub move_dir: Vec2,
    /// A new aim direction, if the device is pointing one.
    pub aim: Option<Vec2>,
    pub fire: bool,
    pub recall_held: bool,
    pub recall_released: bool,
    pub dash: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Fired { shell: usize, supercharged: bool },
    Bounced { shell: usize, pos: Vec2, speed: f32 },
    Settled { shell: usize },
    Recovered { shell: usize },
    RecallStarted { count: usize },
    Caught { shell: usize },
    PerfectCatch { shell: usize },
    TargetHit { target: usize, pos: Vec2 },
    TargetDown { target: usize, pos: Vec2 },
    Dashed,
}

/// The path a recall would cut right now.
#[derive(Debug, Clone, Copy)]
pub struct PreviewLine {
    pub from: Vec2,
    pub to: Vec2,
    /// Whether something would be struck on the way.
    pub hot: bool,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub arena: Arena,
    pub player: Player,
    pub shells: Vec<Shell>,
    pub targets: Vec<Target>,
    pub tunables: Tunables,
    pub time: f32,
    /// Recall is held, so preview lines should show.
    pub recall_held: bool,
    spawn: Vec2,
    next: usize,
    fire_buffer: f32,
    dash_buffer: f32,
    catch: CatchWindow,
}

impl Game {
    pub fn new(arena: Arena, spawn: Vec2) -> Self {
        let spawn = arena.recover(spawn, player::RADIUS);
        let mut game = Self {
            player: Player::new(spawn),
            arena,
            shells: Vec::new(),
            targets: Vec::new(),
            tunables: Tunables::default(),
            time: 0.0,
            recall_held: false,
            spawn,
            next: 0,
            fire_buffer: 0.0,
            dash_buffer: 0.0,
            catch: CatchWindow::default(),
        };
        game.set_clip_size(shell::START_CLIP);
        game
    }

    /// Starts just inside the shape's entrance.
    pub fn from_shape(shape: &ShapeDefinition) -> Self {
        let arena = Arena::from_shape(shape);
        let entrance = Vec2::from(shape.entrance);
        let inwards = (arena.center() - entrance).normalize_or_zero();
        Self::new(arena, entrance + inwards * 2.5)
    }

    pub fn spawn(&self) -> Vec2 {
        self.spawn
    }

    /// Changes the clip, keeping it within the allowed slots.
    pub fn set_clip_size(&mut self, size: usize) {
        let size = size.clamp(shell::START_CLIP, shell::MAX_CLIP);
        let pos = self.player.pos;
        self.shells.resize_with(size, || Shell::idle_at(pos));
        self.next %= size;
    }

    /// Adds a target at the open spot nearest `pos`.
    pub fn add_target(&mut self, pos: Vec2, sway: Vec2) {
        const RADIUS: f32 = 0.8;
        const HEALTH: f32 = 2.0;
        let home = self.arena.recover(pos, RADIUS);
        self.targets.push(Target::new(home, RADIUS, HEALTH, sway));
    }

    /// The Phase 1 practice layout.
    pub fn spawn_dummies(&mut self) {
        let center = self.arena.center();
        for (offset, sway) in [
            (Vec2::new(0.0, -7.0), Vec2::ZERO),
            (Vec2::new(-10.5, -3.0), Vec2::ZERO),
            (Vec2::new(-9.0, 4.0), Vec2::ZERO),
            (Vec2::new(10.5, 2.0), Vec2::new(0.0, 2.5)),
            (Vec2::new(0.0, 1.0), Vec2::new(3.0, 0.0)),
        ] {
            self.add_target(center + offset, sway);
        }
    }

    /// The slot that fires next: the first ready shell in slot order after the last shot.
    pub fn next_shell(&self) -> Option<usize> {
        let n = self.shells.len();
        (0..n)
            .map(|i| (self.next + i) % n)
            .find(|&i| self.shells[i].state == ShellState::Idle)
    }

    /// Where a shot would go now, including aim assist.
    pub fn shot_direction(&self) -> Vec2 {
        aim::assist(
            self.player.aim,
            self.player.pos,
            self.targets.iter().filter(|t| t.alive()).map(|t| t.pos),
            &self.arena,
            self.tunables.assist_strength,
        )
    }

    pub fn recall_preview(&self) -> impl Iterator<Item = PreviewLine> + '_ {
        let to = self.player.pos;
        self.shells
            .iter()
            .filter(|s| s.can_recall())
            .map(move |s| PreviewLine {
                from: s.pos,
                to,
                hot: self.targets.iter().any(|t| {
                    t.alive() && segment_touches_circle(s.pos, to, t.pos, t.radius + shell::RADIUS)
                }),
            })
    }

    pub fn step(&mut self, input: &Input, dt: f32, events: &mut Vec<Event>) {
        self.time += dt;
        for target in &mut self.targets {
            target.step(self.time, dt);
        }
        if input.fire {
            self.fire_buffer = buffer::BUFFER_SECS;
        }
        if input.dash {
            self.dash_buffer = buffer::BUFFER_SECS;
            // The catch tap counts even while the dash itself is cooling down.
            let returning = self
                .shells
                .iter()
                .any(|s| matches!(s.state, ShellState::Recalling | ShellState::Caught));
            if self.catch.tap(self.time, returning) {
                self.upgrade_late_catches(dt, events);
            }
        }
        if let Some(aim) = input.aim.and_then(Vec2::try_normalize) {
            self.player.aim = aim;
        }
        self.recall_held = input.recall_held;

        if self.dash_buffer > 0.0 && self.player.try_dash(input.move_dir) {
            self.dash_buffer = 0.0;
            events.push(Event::Dashed);
        }
        self.player.step(dt, input.move_dir, &self.arena);

        // Recall is deliberately unbuffered: deferring it would let a double-tap swallow a
        // shot once the post-fire lockout expired.
        if input.recall_released {
            self.recall(events);
        }
        if self.fire_buffer > 0.0
            && let Some(index) = self.next_shell()
        {
            self.fire(index, events);
        }
        self.step_shells(dt, events);

        // A press made just before a shell lands waits out the catch flash.
        if !self.shells.iter().any(|s| s.state == ShellState::Caught) {
            self.fire_buffer = (self.fire_buffer - dt).max(0.0);
        }
        self.dash_buffer = (self.dash_buffer - dt).max(0.0);
    }

    fn recall(&mut self, events: &mut Vec<Event>) {
        let mut count = 0;
        for shell in self.shells.iter_mut().filter(|s| s.can_recall()) {
            shell.recall();
            count += 1;
        }
        if count > 0 {
            events.push(Event::RecallStarted { count });
        }
    }

    fn fire(&mut self, index: usize, events: &mut Vec<Event>) {
        let dir = self.shot_direction();
        let mut world = World {
            arena: &self.arena,
            targets: &mut self.targets,
            player_pos: self.player.pos,
            flight_drag: self.tunables.flight_drag,
            recall_end_speed: self.tunables.recall_end_speed,
            events,
        };
        self.shells[index].fire(index, self.player.pos, dir, &mut world);
        self.player.vel -= dir * RECOIL_SPEED;
        self.next = (index + 1) % self.shells.len();
        self.fire_buffer = 0.0;
    }

    fn step_shells(&mut self, dt: f32, events: &mut Vec<Event>) {
        for (index, shell) in self.shells.iter_mut().enumerate() {
            let before = shell.state;
            let mut world = World {
                arena: &self.arena,
                targets: &mut self.targets,
                player_pos: self.player.pos,
                flight_drag: self.tunables.flight_drag,
                recall_end_speed: self.tunables.recall_end_speed,
                events,
            };
            shell.step(index, dt, &mut world);
            if before != ShellState::Recalling || shell.state != ShellState::Caught {
                continue;
            }
            events.push(Event::Caught { shell: index });
            let speed = self.player.vel.length();
            let towards_shell = (shell.prev_pos - self.player.pos).normalize_or_zero();
            let skated_into_it = speed >= SKATE_PASS_SPEED
                && self.player.vel.dot(towards_shell) >= speed * SKATE_PASS_ALIGNMENT;
            let tapped = self.catch.covers(self.time);
            if tapped {
                self.catch.reward();
            }
            if tapped || skated_into_it {
                shell.supercharged = true;
                events.push(Event::PerfectCatch { shell: index });
            }
        }
    }

    /// A tap that lands just after a shell arrives still counts.
    fn upgrade_late_catches(&mut self, dt: f32, events: &mut Vec<Event>) {
        for (index, shell) in self.shells.iter_mut().enumerate() {
            if shell.state == ShellState::Caught
                // Shells have not been advanced for this step yet.
                && shell.state_secs + dt <= LATE_SECS
                && !shell.supercharged
            {
                shell.supercharged = true;
                self.catch.reward();
                events.push(Event::PerfectCatch { shell: index });
            }
        }
    }
}
