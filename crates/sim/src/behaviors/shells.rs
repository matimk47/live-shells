//! The seven shells.

use glam::Vec2;

use crate::content::Tag;
use crate::entity::{Cause, Damage, Ink, Mark, Peer, Tags};
use crate::game::Input;
use crate::hooks::{Cast, Hooks};
use crate::pedestal::Stage;
use crate::registry::Reader;
use crate::shell::{Shell, ShellState};
use crate::tuning::world as tune;
use crate::world::{Impact, Shard};

const IMPLODE_SECS: f32 = 0.4;
/// How much further and harder a Vortex pulls once it is set off.
const IMPLODE_REACH: f32 = 1.4;
const IMPLODE_PULL: f32 = 6.0;

/// Where the stand-in skater starts on most pedestals.
const STAND: Vec2 = Vec2::new(0.0, 3.0);

/// The blast a shell goes off with when another is flown into it.
#[derive(Debug, Clone, Copy)]
struct Burst {
    radius: f32,
    damage: f32,
    force: f32,
}

impl Burst {
    fn read(params: &mut Reader) -> Self {
        Self {
            radius: params.positive("burst_radius"),
            damage: params.positive("burst_damage"),
            force: params.positive("burst_force"),
        }
    }

    fn go(self, cast: &mut Cast) {
        cast.world.impacts.push(Impact {
            pos: cast.shell.pos,
            radius: self.radius,
            force: self.force,
            damage: self.damage,
            tags: Tags::default(),
            fuse: 0.0,
            warn: false,
            hurts_player: false,
        });
    }
}

/// Ricochet and, when set off, a plain blast.
#[derive(Debug)]
pub struct Kinetic {
    burst: Burst,
}

impl Default for Kinetic {
    fn default() -> Self {
        Self {
            burst: Burst {
                radius: 3.0,
                damage: 1.0,
                force: 8.0,
            },
        }
    }
}

impl Kinetic {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            burst: Burst::read(params),
        })
    }
}

impl Hooks for Kinetic {
    fn bursts(&self) -> bool {
        true
    }

    fn on_struck(&mut self, cast: &mut Cast) {
        self.burst.go(cast);
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(STAND);
            stage.post(Vec2::new(1.6, -1.0));
        }
        stage.script(&[(0.3, Vec2::new(-0.55, -1.0))], &[2.3])
    }
}

/// All of its character is in its numbers: slow, massive and barely bouncing.
#[derive(Debug)]
pub struct Heavy;

impl Heavy {
    pub fn make(_params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self)
    }
}

impl Hooks for Heavy {
    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(STAND);
            stage.prop(
                Vec2::new(0.0, 0.0),
                0.9,
                &[Tag::Movable, Tag::Heavy, Tag::Bouncy],
                4.0,
            );
        }
        stage.script(&[(0.4, Vec2::NEG_Y)], &[2.3])
    }
}

/// A wire runs to another shell. Recalling either end sweeps it.
#[derive(Debug)]
pub struct Tether {
    beam_damage: f32,
    shock_power: f32,
    /// Bodies the wire has already cut on this recall.
    cut: Vec<u32>,
}

/// The other end of a wire.
struct End {
    pos: Vec2,
    recalling: bool,
}

/// Where the wire from `shell` ends: at the next shell fired after it, failing that at the
/// one fired just before, so the slot it sits in does not matter. With no other shell in the
/// clip it runs back to the skater.
fn far_end(shell: &Shell, peers: &[Peer], skater: Vec2) -> Option<End> {
    if !shell.is_out() {
        return None;
    }
    if peers.len() == 1 {
        return Some(End {
            pos: skater,
            recalling: false,
        });
    }
    let out = peers.iter().filter(|p| p.is_out());
    let after = out
        .clone()
        .filter(|p| p.age < shell.age)
        .max_by(|a, b| a.age.total_cmp(&b.age));
    let before = || {
        out.filter(|p| p.age > shell.age)
            .min_by(|a, b| a.age.total_cmp(&b.age))
            // A wired shell's own wire already runs here.
            .filter(|p| !p.wired)
    };
    after.or_else(before).map(|p| End {
        pos: p.pos,
        recalling: p.state == ShellState::Recalling,
    })
}

impl Tether {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            beam_damage: params.positive("beam_damage"),
            shock_power: params.positive("shock_power"),
            cut: Vec::new(),
        })
    }
}

impl Hooks for Tether {
    fn on_fire(&mut self, _cast: &mut Cast) {
        self.cut.clear();
    }

    fn on_recall_start(&mut self, _cast: &mut Cast) {
        self.cut.clear();
    }

    fn on_tick(&mut self, cast: &mut Cast, _dt: f32) {
        let Some(end) = far_end(cast.shell, cast.peers, cast.player.pos) else {
            return;
        };
        if cast.shell.state != ShellState::Recalling && !end.recalling {
            return;
        }
        let (a, b) = (cast.shell.pos, end.pos);
        cast.world.slice_shots(a, b, 0.1, cast.events);
        let crossed: Vec<(u32, Vec2)> = cast
            .world
            .bodies()
            .filter(|body| {
                body.solid() && !self.cut.contains(&body.uid) && body.touches_segment(a, b, 0.1)
            })
            .map(|body| {
                let nearest = crate::collision::closest_on_segment(body.pos, a, b);
                (body.uid, (nearest - body.pos).normalize_or_zero())
            })
            .collect();
        for (uid, side) in crossed {
            self.cut.push(uid);
            let damage = Damage {
                amount: self.beam_damage,
                side,
                tags: Tags::of(&[Tag::Conductive]),
                cause: Cause::Beam,
            };
            cast.world.apply_force(uid, -side * tune::BEAM_FORCE);
            cast.world.apply_damage(uid, damage, cast.events);
            cast.world.apply_shock(uid, self.shock_power, cast.events);
        }
    }

    fn strings_wire(&self) -> bool {
        true
    }

    fn marks(&self, shell: &Shell, peers: &[Peer], skater: Vec2, out: &mut Vec<Mark>) {
        if let Some(end) = far_end(shell, peers, skater) {
            out.push(Mark::Line {
                a: shell.pos,
                b: end.pos,
                ink: Ink::Wire,
            });
        }
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(STAND);
            stage.post(Vec2::new(0.0, -0.3));
        }
        stage.script(
            &[(0.3, Vec2::new(-0.6, -1.0)), (0.6, Vec2::new(0.6, -1.0))],
            &[2.0],
        )
    }
}

/// Throws two shards off everything it bounces off or hits in flight.
#[derive(Debug)]
pub struct Prism {
    spread: f32,
    speed: f32,
    secs: f32,
    /// The shell's age at its last split, so a blow reported twice splits once.
    split_at: f32,
}

impl Prism {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            spread: params.within("spread_deg", 1.0, 90.0).to_radians(),
            speed: params.positive("shard_speed"),
            secs: params.positive("shard_secs"),
            split_at: -1.0,
        })
    }

    fn split(&mut self, cast: &mut Cast) {
        // A recall cuts through bodies; nothing is bounced off on the way back.
        let returning = matches!(cast.shell.state, ShellState::Recalling | ShellState::Caught);
        if returning || self.split_at == cast.shell.age {
            return;
        }
        self.split_at = cast.shell.age;
        let heading = cast.shell.vel.normalize_or_zero();
        for turn in [-self.spread, self.spread] {
            cast.world.shards.push(Shard::new(
                cast.shell.pos,
                Vec2::from_angle(turn).rotate(heading) * self.speed,
                self.secs,
                cast.shell.power(),
                cast.shell.stats.tags,
            ));
        }
    }
}

impl Hooks for Prism {
    fn on_fire(&mut self, _cast: &mut Cast) {
        self.split_at = -1.0;
    }

    fn on_bounce(&mut self, cast: &mut Cast) {
        self.split(cast);
    }

    fn on_hit(&mut self, cast: &mut Cast, _uid: u32) {
        self.split(cast);
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(Vec2::new(-2.0, 3.0));
            stage.post(Vec2::new(3.0, -0.6));
            stage.post(Vec2::new(-1.0, -2.2));
        }
        stage.script(&[(0.3, Vec2::new(0.45, -1.0))], &[2.4])
    }
}

/// Gathers loose things, more and more as it slows.
#[derive(Debug)]
pub struct Vortex {
    radius: f32,
    accel: f32,
    /// How fast it left on this flight.
    launch_speed: f32,
    burst: Burst,
    /// Once set off, how long it hauls everything in before it goes.
    implode: Option<f32>,
}

impl Vortex {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            radius: params.positive("pull_radius"),
            accel: params.positive("pull_accel"),
            launch_speed: 0.0,
            burst: Burst::read(params),
            implode: None,
        })
    }
}

impl Hooks for Vortex {
    fn on_fire(&mut self, cast: &mut Cast) {
        self.launch_speed = cast.shell.vel.length();
        self.implode = None;
    }

    fn bursts(&self) -> bool {
        true
    }

    fn on_struck(&mut self, _cast: &mut Cast) {
        self.implode = Some(IMPLODE_SECS);
    }

    fn on_recall_start(&mut self, _cast: &mut Cast) {
        self.implode = None;
    }

    fn on_tick(&mut self, cast: &mut Cast, dt: f32) {
        let strength = self.field_strength(cast.shell);
        if strength <= 0.0 {
            return;
        }
        let center = cast.shell.pos;
        let (reach, accel) = if self.implode.is_some() {
            (self.radius * IMPLODE_REACH, self.accel * IMPLODE_PULL)
        } else {
            (self.radius * strength, self.accel * strength)
        };
        let near: Vec<u32> = cast
            .world
            .bodies()
            .filter(|b| b.solid() && b.pos.distance(center) <= reach)
            .map(|b| b.uid)
            .collect();
        for uid in near {
            cast.world.pull_toward(uid, center, accel * dt);
        }
        if let Some(left) = &mut self.implode {
            *left -= dt;
            if *left <= 0.0 {
                self.implode = None;
                self.burst.go(cast);
            }
        }
    }

    /// The share of its launch speed the shell has lost; all of it once at rest.
    fn field_strength(&self, shell: &Shell) -> f32 {
        if !matches!(
            shell.state,
            ShellState::Launched | ShellState::Flying | ShellState::Sitting
        ) {
            0.0
        } else if self.launch_speed > 0.0 {
            (1.0 - shell.vel.length() / self.launch_speed).clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    fn marks(&self, shell: &Shell, _peers: &[Peer], _skater: Vec2, out: &mut Vec<Mark>) {
        let strength = self.field_strength(shell);
        if strength > 0.0 {
            out.push(Mark::Ring {
                center: shell.pos,
                radius: self.radius * strength,
                ink: Ink::Field,
            });
        }
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(4.0);
        if stage.at(0.0) {
            stage.set(STAND);
            for spot in [(-2.4, -1.0), (2.2, -1.6), (1.4, 0.2), (-1.6, -3.0)] {
                stage.prop(spot.into(), 0.35, &[Tag::Movable, Tag::Magnetic], 1.0);
            }
        }
        stage.script(&[(0.3, Vec2::NEG_Y)], &[3.2])
    }
}

/// Curves towards the side the skater was moving, and mirrors the curve off walls.
#[derive(Debug)]
pub struct Arc {
    turn_per_speed: f32,
    /// Radians per second for this flight.
    turn: f32,
}

impl Arc {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            turn_per_speed: params.positive("turn_per_speed"),
            turn: 0.0,
        })
    }
}

impl Hooks for Arc {
    fn on_fire(&mut self, cast: &mut Cast) {
        let heading = cast.shell.vel.normalize_or_zero();
        self.turn = cast.player.vel.dot(heading.perp()) * self.turn_per_speed;
    }

    fn on_bounce(&mut self, _cast: &mut Cast) {
        self.turn = -self.turn;
    }

    fn on_tick(&mut self, cast: &mut Cast, dt: f32) {
        if matches!(cast.shell.state, ShellState::Launched | ShellState::Flying) {
            cast.shell.vel = Vec2::from_angle(self.turn * dt).rotate(cast.shell.vel);
        }
    }

    fn curves_flight(&self) -> bool {
        true
    }

    fn demo_behavior(&self, stage: &mut Stage) -> Input {
        stage.loop_every(3.4);
        if stage.at(0.0) {
            stage.set(Vec2::new(-2.0, 3.0));
            stage.post(Vec2::new(1.0, -2.2));
        }
        if stage.at(0.3) {
            stage.game.player.vel = Vec2::new(10.0, 0.0);
        }
        stage.script(&[(0.3, Vec2::NEG_Y)], &[2.3])
    }
}

/// Swings out the way the skater is moving as it is recalled.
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
        cast.shell.drift += self.recall_drift(cast.shell.pos, cast.player.pos, cast.player.vel);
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
