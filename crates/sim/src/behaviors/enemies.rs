//! The practice dummy and the four enemy archetypes with obstacle-aware feeler steering.

use glam::Vec2;

use crate::collision::{reflect, sweep_circle};
use crate::content::{Tag, WallKind};
use crate::entity::{Behavior, Body, Cause, Damage, Effects, Ink, Mark, Senses, steer};
use crate::registry::Reader;
use crate::tuning::{combat, shell as shell_tune, world as tune};
use crate::world::{Impact, LaserSeg, Pickup, Shot, ShotKind};

/// How far a turret can see (tightened for fair offscreen rooms).
const SENTINEL_RANGE: f32 = 20.0;
/// The end of the telegraph, during which the aim no longer follows the skater.
const SENTINEL_LOCK_SECS: f32 = 0.25;
/// Pebble-bots this close count as one herd.
const HERD_RANGE: f32 = 6.5;
const HERD_SPACING: f32 = 1.35;
/// Walkers start to turn away this far outside a drop's rim.
const DROP_BERTH: f32 = 0.9;
/// Distance ahead checked by obstacle-avoidance feelers across labyrinth corridors.
const FEELER_REACH: f32 = 5.8;
/// Angles (radians) sampled when wrapping around cover walls, pillars, and chasms.
const FEELER_ANGLES: [f32; 11] = [
    0.0, 0.34, -0.34, 0.68, -0.68, 1.05, -1.05, 1.48, -1.48, 1.92, -1.92,
];
/// Radial bullet burst timing for Bell-Drones.
const DRONE_BURST_COOLDOWN: f32 = 2.85;
const DRONE_BURST_TELEGRAPH: f32 = 0.85;
const DRONE_SHOT_SPEED: f32 = 8.8;

/// Returns normalized clearance `0..=1` along `dir` from `pos`, checking arena walls,
/// pillars, solid non-floor obstacles, and open chasm drops.
fn clearance_along(body: &Body, senses: &Senses, dir: Vec2, reach: f32) -> f32 {
    let travel = dir * reach;
    let mut best = senses
        .arena
        .sweep(body.pos, travel, body.radius + 0.15)
        .map_or(1.0_f32, |hit| hit.t);
    for other in senses.others {
        if other.uid == body.uid || other.floor || other.airborne {
            continue;
        }
        // Treat stationary/heavy blockers as cover to route around; dodge light movers less tightly.
        if other.kind == body.kind {
            continue;
        }
        if let Some(hit) = other.sweep(body.pos, travel) {
            best = best.min(hit.t);
        }
    }
    for &(center, radius) in senses.drops {
        let to_drop = center - body.pos;
        let along = to_drop.dot(dir);
        if along > 0.0 && along < reach {
            let perp = (to_drop - dir * along).length();
            if perp < radius + body.radius + DROP_BERTH {
                let hit_t = ((along - radius - DROP_BERTH) / reach).max(0.0);
                best = best.min(hit_t);
            }
        }
    }
    best
}

/// Obstacle-aware steering combining the room's BFS flow field (macro routing around wide
/// U-shaped walls from across the labyrinth) with local feeler avoidance & ally separation.
pub(crate) fn navigate(body: &Body, senses: &Senses, goal_dir: Vec2, speed: f32) -> Vec2 {
    let raw_desired = goal_dir.normalize_or_zero();
    if raw_desired == Vec2::ZERO {
        return Vec2::ZERO;
    }
    // Use the BFS flow field when chasing through cover or far across the room so enemies
    // never stall behind wide U-walls; keep local desired vector when sightline is clear.
    let direct_clear = senses
        .arena
        .sweep(body.pos, senses.player_pos - body.pos, body.radius * 0.9)
        .is_none();
    let desired =
        if !direct_clear && let Some(flow) = senses.nav.and_then(|n| n.direction(body.pos)) {
            (flow * 0.85 + raw_desired * 0.15).normalize_or(flow)
        } else {
            raw_desired
        };

    // Soft separation from nearby peers so squads fan out across lanes.
    let mut separation = Vec2::ZERO;
    for other in senses.others {
        if other.uid == body.uid || other.floor || other.airborne != body.airborne {
            continue;
        }
        let offset = body.pos - other.pos;
        let dist = offset.length();
        let min_sep = body.radius * 2.5 + 0.6;
        if dist > 0.001 && dist < min_sep {
            separation += offset / dist * ((min_sep - dist) / min_sep) * 0.85;
        }
    }

    // Persistent side bias stops units from oscillating left-right behind a centered pillar.
    let side_bias = if body.uid.is_multiple_of(2) {
        1.0_f32
    } else {
        -1.0
    };

    let mut best_dir = desired;
    let mut best_score = f32::NEG_INFINITY;
    for &angle in &FEELER_ANGLES {
        let candidate = Vec2::from_angle(angle * side_bias).rotate(desired);
        let clear = clearance_along(body, senses, candidate, FEELER_REACH);
        let align = candidate.dot(desired);
        // Prefer straight open lanes, else wrap cleanly with a slight consistent side preference.
        let bias = if angle > 0.0 { 0.04 } else { 0.0 };
        let score = align * 0.65 + clear * 1.45 + bias;
        if score > best_score {
            best_score = score;
            best_dir = candidate;
        }
    }

    let blended = (best_dir + separation * 0.55).normalize_or_zero();
    let wish = blended * speed;
    if body.vel.length() > speed * 1.4 {
        // Don't let leg-steering curve a hard knockback sideways out of a chasm.
        return Vec2::ZERO;
    }
    around_drops(senses.drops, body.pos, wish)
}

/// Bends a walker's chosen velocity round any drop ahead. Only its own legs are steered: a
/// knock still carries it over the edge.
fn around_drops(drops: &[(Vec2, f32)], pos: Vec2, wish: Vec2) -> Vec2 {
    drops.iter().fold(wish, |wish, &(center, radius)| {
        let offset = pos - center;
        let out = offset.normalize_or(Vec2::Y);
        let inwards = -wish.dot(out);
        if offset.length() >= radius + DROP_BERTH || inwards <= 0.0 {
            return wish;
        }
        // Walk round the rim rather than stop dead against it.
        let side = if out.perp().dot(wish) < 0.0 {
            -out.perp()
        } else {
            out.perp()
        };
        (wish + (out + side) * inwards).clamp_length_max(wish.length())
    })
}

/// Stands still or sways, and reforms after being broken.
#[derive(Debug)]
pub struct Dummy {
    pub home: Vec2,
    pub sway: Vec2,
}

impl Behavior for Dummy {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        body.pos = self.home + self.sway * (senses.time * 0.9).sin();
    }
}

/// Draws a line, waits, then sends one slow shot along it.
#[derive(Debug)]
pub struct Sentinel {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    wait: f32,
    /// Time left on the telegraph, while aiming.
    aiming: Option<f32>,
    line: (Vec2, Vec2),
}

impl Sentinel {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let telegraph = params.within(
            "telegraph_secs",
            combat::TELEGRAPH_MIN_SECS,
            combat::TELEGRAPH_MAX_SECS,
        );
        let shot_speed = params.within(
            "shot_speed",
            combat::PROJECTILE_MIN_SPEED,
            combat::PROJECTILE_MAX_SPEED,
        );
        let cooldown = params.positive("cooldown_secs");
        Box::new(Self {
            telegraph,
            shot_speed,
            cooldown,
            wait: cooldown * 0.4,
            aiming: None,
            line: (Vec2::ZERO, Vec2::ZERO),
        })
    }
}

impl Behavior for Sentinel {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let towards = senses.player_pos - body.pos;
        let dist = towards.length().max(0.01);
        let radial = towards / dist;

        // Slowly creep closer when far, back off when crowded, and drift slightly sideways
        // so turrets keep lively pressure while maintaining preferred firing range.
        let locked = self.aiming.is_some_and(|left| left <= SENTINEL_LOCK_SECS);
        if !locked {
            let sign = if body.uid.is_multiple_of(2) {
                1.0_f32
            } else {
                -1.0
            };
            let desired_range = 11.5;
            let range_push = if dist > 14.5 {
                ((dist - desired_range) / 5.0).clamp(0.35, 1.0)
            } else if dist < 8.0 {
                -0.85
            } else {
                0.0
            };
            let strafe = radial.perp() * sign * 0.35;
            let move_goal = radial * range_push + strafe;
            let speed = if self.aiming.is_some() { 1.4 } else { 2.75 };
            let wish = if move_goal.length_squared() > 0.01 {
                navigate(body, senses, move_goal.normalize(), speed)
            } else {
                Vec2::ZERO
            };
            steer(body, wish, 5.2, senses.dt);
        } else {
            steer(body, Vec2::ZERO, 6.0, senses.dt);
        }

        if self.aiming.is_none() {
            self.wait -= senses.dt * senses.tempo;
            if self.wait > 0.0
                || dist > SENTINEL_RANGE
                || !senses.arena.line_clear(body.pos, senses.player_pos)
            {
                return;
            }
            body.facing = radial;
        }
        let left = self.aiming.map_or(self.telegraph, |left| left - senses.dt);
        if left > SENTINEL_LOCK_SECS {
            body.facing = radial;
        }
        let muzzle = body.pos + body.facing * (body.radius + 0.3);
        let reach = body.facing * 48.0;
        // The line ends where the shot would, so cover can be seen to work.
        let cover = senses
            .others
            .iter()
            .filter(|o| o.uid != body.uid && !o.floor && !o.airborne)
            .filter_map(|o| o.sweep(muzzle, reach));
        let end = senses
            .arena
            .sweep_projectile(muzzle, reach, 0.0)
            .map(|(h, _)| h)
            .into_iter()
            .chain(cover)
            .fold(1.0f32, |end, hit| end.min(hit.t));
        self.line = (muzzle, muzzle + reach * end);
        if left <= 0.0 {
            // Fire a crisp 3-bolt fan so cover and bullet slicing both shine.
            for deg in [-16.0_f32, 0.0, 16.0] {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(body.facing);
                let muzzle_fan = body.pos + dir * (body.radius + 0.3);
                fx.shots.push(Shot::with_kind(
                    muzzle_fan,
                    dir * self.shot_speed,
                    ShotKind::Dart,
                ));
            }
            self.aiming = None;
            self.wait = self.cooldown;
        } else {
            self.aiming = Some(left);
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.aiming = None;
        self.wait = self.wait.max(self.cooldown * 0.5);
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if self.aiming.is_some() {
            let (a, b) = self.line;
            out.push(Mark::Line {
                a,
                b,
                ink: Ink::Telegraph,
            });
            let len = (b - a).length().min(22.0);
            for deg in [-16.0_f32, 16.0] {
                let dir = Vec2::from_angle(deg.to_radians()).rotate(body.facing);
                let sa = body.pos + dir * (body.radius + 0.3);
                out.push(Mark::Line {
                    a: sa,
                    b: sa + dir * len,
                    ink: Ink::Warning,
                });
            }
        }
    }
}

/// Navigates around cover to intercept the skater behind a shield that turns smoothly.
#[derive(Debug)]
pub struct ShieldCrab {
    speed: f32,
    turn: f32,
    half_arc: f32,
}

impl ShieldCrab {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            speed: params.positive("speed"),
            turn: params.positive("turn_deg_per_sec").to_radians(),
            half_arc: params.within("armor_half_deg", 0.0, 180.0).to_radians(),
        })
    }
}

impl Behavior for ShieldCrab {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let to_player = senses.player_pos - body.pos;
        // Lead the player slightly when closing across larger open basins.
        let lead = if to_player.length() > 5.0 {
            senses.player_pos + senses.player_vel * 0.38
        } else {
            senses.player_pos
        };
        let nav_goal = (lead - body.pos).normalize_or(body.facing);
        let wish = if to_player.length() > body.radius + 0.55 {
            navigate(body, senses, nav_goal, self.speed)
        } else {
            Vec2::ZERO
        };

        // Keep shield angled toward the skater while moving cleanly around cover.
        let shield_target = to_player.normalize_or(body.facing);
        let most = self.turn * senses.dt;
        let turn = body.facing.angle_to(shield_target).clamp(-most, most);
        body.facing = Vec2::from_angle(turn).rotate(body.facing).normalize();
        steer(body, wish, 6.0, senses.dt);
    }

    /// Light blows on the front glance off. Heavy things, blasts and crushing get through.
    fn resist(&self, body: &Body, damage: &Damage) -> f32 {
        let aimed = matches!(damage.cause, Cause::Shell | Cause::Shard | Cause::Beam);
        let guarded = body.facing.angle_to(damage.side).abs() <= self.half_arc;
        if aimed && guarded && !damage.tags.has(Tag::Heavy) {
            0.0
        } else {
            damage.amount
        }
    }
}

/// Floats tactically around the skater, orbiting at mid-range and pulsing radial chime orbs.
#[derive(Debug)]
pub struct BellDrone {
    drift: f32,
    wait: f32,
    telegraph: Option<f32>,
    spin: f32,
}

impl BellDrone {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            drift: params.positive("drift"),
            wait: 1.4,
            telegraph: None,
            spin: 0.0,
        })
    }
}

impl Behavior for BellDrone {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let to_player = senses.player_pos - body.pos;
        let dist = to_player.length().max(0.01);
        let radial = to_player / dist;
        let sign = if body.uid.is_multiple_of(2) {
            1.0_f32
        } else {
            -1.0
        };
        let tangent = radial.perp() * sign;

        // Maintain comfortable flanking distance (~8.0–11.5 m) with gentle weaving.
        let desired_dist = 9.0 + (senses.time * 0.7 + body.uid as f32).sin() * 2.2;
        let radial_pull = ((dist - desired_dist) / 4.0).clamp(-1.0, 1.0);
        let goal_dir = (tangent * 0.85 + radial * radial_pull).normalize_or(tangent);
        let wish = navigate(body, senses, goal_dir, self.drift.max(2.6));
        steer(body, wish, 5.2, senses.dt);
        body.facing = radial;

        // Periodic telegraphed 5-orb radial chime burst (easy to slice with recall!).
        self.spin += senses.dt * 0.85 * sign;
        if let Some(left) = self.telegraph {
            let next = left - senses.dt;
            if next <= 0.0 {
                let count = 5;
                for i in 0..count {
                    let a = self.spin + i as f32 / count as f32 * std::f32::consts::TAU;
                    let dir = Vec2::from_angle(a);
                    let muzzle = body.pos + dir * (body.radius + 0.28);
                    fx.shots.push(Shot::with_kind(
                        muzzle,
                        dir * DRONE_SHOT_SPEED,
                        ShotKind::Chime,
                    ));
                }
                self.telegraph = None;
                self.wait = DRONE_BURST_COOLDOWN;
            } else {
                self.telegraph = Some(next);
            }
        } else {
            self.wait -= senses.dt * senses.tempo;
            if self.wait <= 0.0 && dist < 18.5 {
                self.telegraph = Some(DRONE_BURST_TELEGRAPH);
            }
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.telegraph = None;
        self.wait = self.wait.max(DRONE_BURST_COOLDOWN * 0.5);
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if let Some(left) = self.telegraph {
            let grow = 1.0 + (1.0 - left / DRONE_BURST_TELEGRAPH).clamp(0.0, 1.0) * 1.1;
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius * grow,
                ink: Ink::Telegraph,
            });
        }
    }

    /// Ringing one out cleanly leaves a shimmer behind.
    fn died(&mut self, body: &Body, damage: &Damage, fx: &mut Effects) {
        if matches!(
            damage.cause,
            Cause::Shell | Cause::Shard | Cause::Beam | Cause::Shock
        ) {
            fx.pickups.push(Pickup {
                pos: body.pos,
                left: tune::PICKUP_SECS,
            });
        }
    }
}

/// Flanks around cover in loose pincer herds to pressure the skater from multiple angles.
#[derive(Debug)]
pub struct PebbleBot {
    speed: f32,
}

impl PebbleBot {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            speed: params.positive("speed"),
        })
    }
}

impl Behavior for PebbleBot {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let mut middle = Vec2::ZERO;
        let mut herd = 0;
        let mut apart = Vec2::ZERO;
        for other in senses.others.iter().filter(|o| o.uid != body.uid) {
            let offset = body.pos - other.pos;
            let distance = offset.length();
            if other.kind == body.kind && distance < HERD_RANGE {
                middle += other.pos;
                herd += 1;
                apart += offset.normalize_or_zero() * (HERD_SPACING - distance).max(0.0) * 3.0;
            }
        }
        let together = if herd > 0 {
            (middle / herd as f32 - body.pos).normalize_or_zero() * 0.35
        } else {
            Vec2::ZERO
        };

        let to_player = senses.player_pos - body.pos;
        let chase = to_player.normalize_or_zero();
        // Give each bot a slight pincer arc offset while far away so herds split around cover.
        let flank_sign = match body.uid % 3 {
            0 => -0.45_f32,
            1 => 0.45,
            _ => 0.0,
        };
        let flank = if to_player.length() > 5.0 {
            chase.perp() * flank_sign
        } else {
            Vec2::ZERO
        };
        let raw_dir = (chase + flank + together + apart).normalize_or(chase);
        let wish = navigate(body, senses, raw_dir, self.speed);
        steer(body, wish, 7.2, senses.dt);
        body.facing = chase;
    }
}

#[derive(Debug, Clone, Copy)]
enum ChargerState {
    Stalk,
    Windup { left: f32 },
    Rush { dir: Vec2, left: f32 },
}

/// Aggressive furnace construct that hunts the skater, telegraphs a brief wind-up,
/// launches like a high-speed jukable homing missile, and detonates into an explosive blast.
#[derive(Debug)]
pub struct Charger {
    walk_speed: f32,
    charge_speed: f32,
    charge_range: f32,
    windup_secs: f32,
    rush_secs: f32,
    turn_rate: f32,
    state: ChargerState,
    detonated: bool,
}

impl Charger {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        Box::new(Self {
            walk_speed: params.positive("walk_speed"),
            charge_speed: params.positive("charge_speed"),
            charge_range: params.positive("charge_range"),
            windup_secs: params.within("windup_secs", 0.25, 1.5),
            rush_secs: params.within("rush_secs", 0.3, 2.0),
            turn_rate: params.within("turn_deg_per_sec", 20.0, 240.0).to_radians(),
            state: ChargerState::Stalk,
            detonated: false,
        })
    }

    fn detonate(&mut self, body: &mut Body, fx: &mut Effects) {
        if self.detonated {
            return;
        }
        self.detonated = true;
        if let Some(blast) = body.blast {
            fx.impacts.push(Impact {
                pos: body.pos,
                radius: blast.radius,
                force: blast.force,
                damage: blast.damage,
                tags: body.tags,
                fuse: 0.0,
                warn: false,
                hurts_player: true,
            });
        }
        body.dead = true;
    }
}

impl Behavior for Charger {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let to_player = senses.player_pos - body.pos;
        let dist = to_player.length();
        let radial = to_player.normalize_or(body.facing);

        match self.state {
            ChargerState::Stalk => {
                body.facing = radial;
                let wish = navigate(body, senses, radial, self.walk_speed);
                steer(body, wish, 7.0, senses.dt);
                if dist <= self.charge_range && senses.arena.line_clear(body.pos, senses.player_pos)
                {
                    self.state = ChargerState::Windup {
                        left: self.windup_secs,
                    };
                }
            }
            ChargerState::Windup { left } => {
                let next = left - senses.dt;
                body.facing = radial;
                // Slight dramatic pullback crouch while priming the core.
                steer(body, -radial * 1.4, 14.0, senses.dt);
                if next <= 0.0 {
                    let lead = senses.player_pos + senses.player_vel * 0.16;
                    let dir = (lead - body.pos).normalize_or(radial);
                    body.facing = dir;
                    self.state = ChargerState::Rush {
                        dir,
                        left: self.rush_secs,
                    };
                } else {
                    self.state = ChargerState::Windup { left: next };
                }
            }
            ChargerState::Rush { mut dir, left } => {
                let next = left - senses.dt;
                // Homing-missile steering with capped turn rate: curves menacingly toward a
                // running target, yet a crisp perpendicular dash or pillar wrap jukes it past!
                let angle_err = dir.angle_to(radial);
                let max_turn = self.turn_rate * senses.dt;
                dir = Vec2::from_angle(angle_err.clamp(-max_turn, max_turn))
                    .rotate(dir)
                    .normalize_or(dir);
                body.facing = dir;
                steer(body, dir * self.charge_speed, 96.0, senses.dt);

                let hit_player = dist <= body.radius + 1.05;
                let hit_wall = senses
                    .arena
                    .sweep(body.pos, dir * (body.radius + 0.42), body.radius * 0.85)
                    .is_some();
                if hit_player || hit_wall || next <= 0.0 {
                    self.detonate(body, fx);
                } else {
                    self.state = ChargerState::Rush { dir, left: next };
                }
            }
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.state = ChargerState::Stalk;
    }

    fn died(&mut self, _body: &Body, _damage: &Damage, _fx: &mut Effects) {
        // World::apply_damage already spawns the Tag::Explosive blast on death.
        self.detonated = true;
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        match self.state {
            ChargerState::Stalk => {}
            ChargerState::Windup { left } => {
                let t = (1.0 - left / self.windup_secs).clamp(0.0, 1.0);
                let blast_r = body.blast.map_or(3.6, |b| b.radius);
                out.push(Mark::Line {
                    a: body.pos,
                    b: body.pos + body.facing * (self.charge_range * 0.85),
                    ink: Ink::Telegraph,
                });
                out.push(Mark::Ring {
                    center: body.pos,
                    radius: body.radius + (blast_r - body.radius) * t,
                    ink: Ink::Blast,
                });
            }
            ChargerState::Rush { .. } => {
                let blast_r = body.blast.map_or(3.6, |b| b.radius);
                out.push(Mark::Ring {
                    center: body.pos,
                    radius: blast_r * 0.72,
                    ink: Ink::Telegraph,
                });
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum LaserState {
    Cool {
        wait: f32,
    },
    Charge {
        dir: Vec2,
        left: f32,
        sweep_sign: f32,
    },
    Fire {
        dir: Vec2,
        left: f32,
        sweep_sign: f32,
    },
}

/// Traces a straight solar laser that stops on walls, pillars, cover bodies, and player shells:
/// - Passes cleanly through `WallKind::Grate`
/// - Stops cleanly on the first wall/pillar/mirror (no ricochets when `base_bounces == 0`)
/// - **Truncates cleanly on player shells** so players can park or recall shells to block the beam!
fn trace_laser(
    origin: Vec2,
    mut dir: Vec2,
    self_uid: u32,
    senses: &Senses,
    base_bounces: u32,
    hot: bool,
    out: &mut Vec<LaserSeg>,
) {
    const MAX_LEN: f32 = 42.0;
    let mut from = origin;
    let mut bounces_left = base_bounces;
    let mut mirrored = false;

    for _ in 0..=base_bounces {
        let travel = dir * MAX_LEN;
        let mut best_t = 1.0_f32;
        let mut hit_normal = Vec2::ZERO;
        let mut hit_mirror = false;
        let mut hit_stop = false;

        if let Some((hit, seg_hit)) = senses.arena.sweep_projectile(from, travel, 0.04) {
            best_t = hit.t;
            hit_normal = hit.normal;
            hit_mirror = seg_hit.is_some_and(|w| w.kind == WallKind::Mirror);
        }

        for other in senses.others {
            if other.uid == self_uid || other.floor || other.airborne {
                continue;
            }
            if let Some(hit) = other.sweep(from, travel)
                && hit.t < best_t
            {
                best_t = hit.t;
                hit_normal = hit.normal;
                hit_mirror = other.tags.has(Tag::Reflector);
                // Explosive props stop the beam only when charging; hot beams ignite them!
                hit_stop = !hit_mirror && !other.tags.has(Tag::Explosive);
            }
        }

        // Player shells in the arena act as crisp physical laser-blocking pylons!
        for shell in senses.shells {
            if !shell.is_out() {
                continue;
            }
            if let Some(hit) = sweep_circle(from, travel, shell.pos, shell_tune::RADIUS + 0.14)
                && hit.t < best_t
            {
                best_t = hit.t;
                hit_normal = hit.normal;
                hit_mirror = false;
                hit_stop = true;
            }
        }

        let end = from + travel * best_t;
        out.push(LaserSeg {
            a: from,
            b: end,
            hot,
            mirrored,
        });

        if hit_stop || best_t >= 1.0 || hit_normal == Vec2::ZERO || bounces_left == 0 {
            break;
        }
        if hit_mirror {
            mirrored = true;
        }
        bounces_left -= 1;
        dir = reflect(dir, hit_normal).normalize_or(dir);
        from = end + hit_normal * 0.06;
    }
}

/// **Prism Lancer**: fires slow, readable straight solar lasers that ignite explosives and
/// can be blocked by cover or player shells.
#[derive(Debug)]
pub struct PrismLancer {
    telegraph_secs: f32,
    fire_secs: f32,
    cooldown_secs: f32,
    sweep_rate: f32,
    bounces: u32,
    state: LaserState,
}

impl PrismLancer {
    pub fn make(params: &mut Reader) -> Box<dyn Behavior> {
        let telegraph_secs = params.within(
            "telegraph_secs",
            combat::TELEGRAPH_MIN_SECS,
            combat::TELEGRAPH_MAX_SECS,
        );
        let fire_secs = params.within("fire_secs", 0.4, 2.5);
        let cooldown_secs = params.positive("cooldown_secs");
        let sweep_rate = params.within("sweep_deg_per_sec", 0.0, 90.0).to_radians();
        let bounces = params.within("bounces", 0.0, 4.0).round() as u32;
        Box::new(Self {
            telegraph_secs,
            fire_secs,
            cooldown_secs,
            sweep_rate,
            bounces,
            state: LaserState::Cool {
                wait: cooldown_secs * 0.45,
            },
        })
    }
}

impl Behavior for PrismLancer {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        let to_player = senses.player_pos - body.pos;
        let dist = to_player.length().max(0.01);
        let radial = to_player / dist;
        let sign = if body.uid.is_multiple_of(2) {
            1.0_f32
        } else {
            -1.0
        };

        match self.state {
            LaserState::Cool { wait } => {
                body.facing = radial;
                let pull = ((dist - 13.0) / 4.5).clamp(-1.0, 1.0);
                let move_goal = (radial * pull + radial.perp() * sign * 0.55).normalize_or(radial);
                let wish = navigate(body, senses, move_goal, 3.2);
                steer(body, wish, 5.5, senses.dt);

                let next = wait - senses.dt * senses.tempo;
                if next <= 0.0
                    && dist <= 24.0
                    && senses.arena.line_clear(body.pos, senses.player_pos)
                {
                    // Start swept gently to one side so the slow beam is clearly readable & dodgeable.
                    let start_dir = Vec2::from_angle(-sign * 0.24).rotate(radial);
                    self.state = LaserState::Charge {
                        dir: start_dir,
                        left: self.telegraph_secs,
                        sweep_sign: sign,
                    };
                } else {
                    self.state = LaserState::Cool { wait: next };
                }
            }
            LaserState::Charge {
                dir,
                left,
                sweep_sign,
            } => {
                steer(body, Vec2::ZERO, 9.0, senses.dt);
                body.facing = dir;
                let muzzle = body.pos + dir * (body.radius + 0.18);
                trace_laser(
                    muzzle,
                    dir,
                    body.uid,
                    senses,
                    self.bounces,
                    false,
                    &mut fx.lasers,
                );
                let next = left - senses.dt;
                if next <= 0.0 {
                    self.state = LaserState::Fire {
                        dir,
                        left: self.fire_secs,
                        sweep_sign,
                    };
                } else {
                    self.state = LaserState::Charge {
                        dir,
                        left: next,
                        sweep_sign,
                    };
                }
            }
            LaserState::Fire {
                mut dir,
                left,
                sweep_sign,
            } => {
                steer(body, Vec2::ZERO, 9.0, senses.dt);
                dir = Vec2::from_angle(sweep_sign * self.sweep_rate * senses.dt)
                    .rotate(dir)
                    .normalize_or(dir);
                body.facing = dir;
                let muzzle = body.pos + dir * (body.radius + 0.18);
                trace_laser(
                    muzzle,
                    dir,
                    body.uid,
                    senses,
                    self.bounces,
                    true,
                    &mut fx.lasers,
                );
                let next = left - senses.dt;
                if next <= 0.0 {
                    self.state = LaserState::Cool {
                        wait: self.cooldown_secs,
                    };
                } else {
                    self.state = LaserState::Fire {
                        dir,
                        left: next,
                        sweep_sign,
                    };
                }
            }
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        self.state = LaserState::Cool {
            wait: self.cooldown_secs * 0.7,
        };
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if matches!(
            self.state,
            LaserState::Charge { .. } | LaserState::Fire { .. }
        ) {
            out.push(Mark::Ring {
                center: body.pos,
                radius: body.radius + 0.52,
                ink: if matches!(self.state, LaserState::Fire { .. }) {
                    Ink::Telegraph
                } else {
                    Ink::Warning
                },
            });
        }
    }
}
