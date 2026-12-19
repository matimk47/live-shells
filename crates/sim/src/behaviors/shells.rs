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
use crate::world::Shard;

/// Where the stand-in skater starts on most pedestals.
const STAND: Vec2 = Vec2::new(0.0, 3.0);

/// Ricochet and nothing else.
#[derive(Debug)]
pub struct Kinetic;

impl Kinetic {
    pub fn make(_params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self)
    }
}

impl Hooks for Kinetic {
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

/// Throws two shards off its first bounce, making three with itself.
#[derive(Debug)]
pub struct Prism {
    spread: f32,
    speed: f32,
    secs: f32,
    split: bool,
}

impl Prism {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            spread: params.within("spread_deg", 1.0, 90.0).to_radians(),
            speed: params.positive("shard_speed"),
            secs: params.positive("shard_secs"),
            split: false,
        })
    }
}

impl Hooks for Prism {
    fn on_fire(&mut self, _cast: &mut Cast) {
        self.split = false;
    }

    fn on_bounce(&mut self, cast: &mut Cast) {
        if self.split {
            return;
        }
        self.split = true;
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

/// Gathers loose things while it rests.
#[derive(Debug)]
pub struct Vortex {
    radius: f32,
    accel: f32,
}

impl Vortex {
    pub fn make(params: &mut Reader) -> Box<dyn Hooks> {
        Box::new(Self {
            radius: params.positive("pull_radius"),
            accel: params.positive("pull_accel"),
        })
    }
}

impl Hooks for Vortex {
    fn on_tick(&mut self, cast: &mut Cast, dt: f32) {
        if cast.shell.state != ShellState::Sitting {
            return;
        }
        let center = cast.shell.pos;
        let near: Vec<u32> = cast
            .world
            .bodies()
            .filter(|b| b.solid() && b.pos.distance(center) <= self.radius)
            .map(|b| b.uid)
            .collect();
        for uid in near {
            cast.world.pull_toward(uid, center, self.accel * dt);
        }
    }

    fn marks(&self, shell: &Shell, _peers: &[Peer], _skater: Vec2, out: &mut Vec<Mark>) {
        if shell.state == ShellState::Sitting {
            out.push(Mark::Ring {
                center: shell.pos,
                radius: self.radius,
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
