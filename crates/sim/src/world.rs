//! Everything in a clearing besides the skater and their shells, and the universal verbs:
//! `apply_force`, `apply_damage`, `apply_shock`, `trigger_bounce`, `pull_toward`.

use glam::Vec2;

use crate::modes::{ChallengeSeal, SealSet};

use crate::arena::{Arena, SPIKE_DAMAGE};
use crate::collision::{Hit, closest_on_segment, reflect, segments_distance};
use crate::content::{Tag, WallKind};
use crate::entity::{
    Behavior, Body, Cause, Damage, Effects, Ink, Mark, Outcome, Pass, Peer, Seen, Senses, Tags,
};
use crate::game::Event;
use crate::nav::NavField;
use crate::player::Player;
use crate::props::{self, BODY_BREAK_SPEED, Prop, SKATER_BREAK_SPEED};
use crate::shell::{Shell, ShellState};
use crate::trace::{self, Blocker, Meet};
use crate::tuning::{player as player_tune, shell as shell_tune, world as tune};

#[derive(Debug)]
pub struct Entity {
    pub body: Body,
    pub mind: Box<dyn Behavior>,
}

/// Visual projectile archetype set by the firing behavior (no pairwise ID checks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShotKind {
    #[default]
    Dart,
    Chime,
    Bastion,
    Prism,
}

/// How long a returning shell's blow is remembered.
const PASS_MEMORY_SECS: f32 = 3.0;

/// How far from its mark a banking shot may strike and still come off the wall.
const BANK_SLACK: f32 = 0.5;

/// Extra margin around a hostile shot/laser where dashing counts as a Close Call dodge.
const NEAR_MISS_MARGIN: f32 = 1.15;
/// Cooldown between laser/charger NearMiss callouts so one beam can't be farmed.
const NEAR_MISS_COOLDOWN_SECS: f32 = 0.35;

/// Where a shot last came off a mirror or reflector.
#[derive(Debug, Clone, Copy)]
pub struct ShotTurn {
    pub at: Vec2,
    /// Velocity on the way in.
    pub incoming: Vec2,
    pub was_friendly: bool,
    /// Seconds since.
    pub age: f32,
}

/// An enemy projectile.
#[derive(Debug, Clone, Copy)]
pub struct Shot {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    /// Turned back by a mirror, it now hurts foes instead.
    pub friendly: bool,
    pub left: f32,
    pub kind: ShotKind,
    /// Ensures a single projectile awards at most one Close Call dodge.
    pub near_missed: bool,
    pub turn: Option<ShotTurn>,
    /// The marked point on an ordinary wall that this shot alone may bank off, until it has
    /// turned.
    pub bank: Option<Vec2>,
}

impl Shot {
    /// Seconds in the air, or since its last turn.
    pub fn leg_age(&self) -> f32 {
        self.turn.map_or(tune::SHOT_SECS - self.left, |t| t.age)
    }

    pub fn new(pos: Vec2, vel: Vec2) -> Self {
        Self::with_kind(pos, vel, ShotKind::Dart)
    }

    pub fn with_kind(pos: Vec2, vel: Vec2, kind: ShotKind) -> Self {
        Self {
            pos,
            prev_pos: pos,
            vel,
            friendly: false,
            left: tune::SHOT_SECS,
            kind,
            near_missed: false,
            turn: None,
            bank: None,
        }
    }
}

/// A short-lived splinter of light that strikes like a small shell.
#[derive(Debug, Clone)]
pub struct Shard {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    pub left: f32,
    pub damage: f32,
    pub tags: Tags,
    pub(crate) touched: Vec<u32>,
}

impl Shard {
    pub fn new(pos: Vec2, vel: Vec2, secs: f32, damage: f32, tags: Tags) -> Self {
        Self {
            pos,
            prev_pos: pos,
            vel,
            left: secs,
            damage,
            tags,
            touched: Vec::new(),
        }
    }
}

/// An area effect: a crystal bursting or a slab landing.
#[derive(Debug, Clone, Copy)]
pub struct Impact {
    pub pos: Vec2,
    pub radius: f32,
    pub force: f32,
    pub damage: f32,
    pub tags: Tags,
    pub fuse: f32,
    /// Show where it will land while the fuse burns.
    pub warn: bool,
    /// True for hostile detonations (such as charging bombers) that hurt the skater.
    pub hurts_player: bool,
}

/// A mark that fades on its own.
#[derive(Debug, Clone, Copy)]
pub struct Flash {
    pub mark: Mark,
    pub left: f32,
    pub secs: f32,
}

impl Flash {
    pub fn new(mark: Mark, secs: f32) -> Self {
        Self {
            mark,
            left: secs,
            secs,
        }
    }
}

/// Something lying on the floor for the skater to collect.
#[derive(Debug, Clone, Copy)]
pub struct Pickup {
    pub pos: Vec2,
    pub left: f32,
}

/// A beam segment emitted by a laser behavior (rebuilt each fixed tick).
/// `hot` segments damage the skater and ignite explosive props; preview segments warn safely.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaserSeg {
    pub a: Vec2,
    pub b: Vec2,
    pub hot: bool,
    /// True after bouncing off a `Mirror` wall or `Tag::Reflector` prism.
    pub mirrored: bool,
}

/// How fast foes reload, as a share of what their `.ron` files say.
#[derive(Debug, Clone, Copy)]
pub struct Tempo(pub f32);

impl Default for Tempo {
    fn default() -> Self {
        Self(1.0)
    }
}

#[derive(Debug)]
struct FollowUp {
    shot: Shot,
    owner: u32,
    delay: f32,
}

#[derive(Debug, Default)]
pub struct World {
    pub seals: SealSet,
    pub tempo: Tempo,
    pub entities: Vec<Entity>,
    pub shots: Vec<Shot>,
    follow_ups: Vec<FollowUp>,
    pub shards: Vec<Shard>,
    pub impacts: Vec<Impact>,
    pub flashes: Vec<Flash>,
    pub pickups: Vec<Pickup>,
    pub lasers: Vec<LaserSeg>,
    /// Breakable clutter. Not entities: nothing collides with it or aims at it.
    pub props: Vec<Prop>,
    /// What returning shells have just been through.
    passes: Vec<Pass>,
    last_uid: u32,
    had_foes: bool,
    pub cleared: bool,
    near_miss_cooldown: f32,
}

impl World {
    pub fn spawn(&mut self, mut body: Body, mind: Box<dyn Behavior>) -> u32 {
        self.last_uid += 1;
        body.uid = self.last_uid;
        if body.foe {
            self.had_foes = true;
            self.cleared = false;
        }
        self.entities.push(Entity { body, mind });
        self.last_uid
    }

    /// A returning shell has struck `uid`.
    pub(crate) fn note_pass(&mut self, uid: u32, shell: usize) {
        self.passes.push(Pass {
            uid,
            shell,
            age: 0.0,
        });
    }

    /// Empties the clearing. Ids are never used again, as shells and wires remember the
    /// ones they have struck.
    pub fn clear(&mut self) {
        *self = Self {
            last_uid: self.last_uid,
            tempo: self.tempo,
            seals: self.seals,
            ..Self::default()
        };
    }

    pub fn get(&self, uid: u32) -> Option<&Entity> {
        self.entities.iter().find(|e| e.body.uid == uid)
    }

    fn get_mut(&mut self, uid: u32) -> Option<&mut Entity> {
        self.entities.iter_mut().find(|e| e.body.uid == uid)
    }

    /// Bodies that are currently in play.
    pub fn bodies(&self) -> impl Iterator<Item = &Body> {
        self.entities.iter().map(|e| &e.body).filter(|b| b.alive())
    }

    /// Momentum for anything `movable`.
    pub fn apply_force(&mut self, uid: u32, impulse: Vec2) {
        if let Some(e) = self.get_mut(uid)
            && e.body.tags.has(Tag::Movable)
        {
            e.body.vel += impulse / e.body.mass;
        }
    }

    /// Draws anything `movable` or `magnetic` towards a point, settling it once close.
    pub fn pull_toward(&mut self, uid: u32, point: Vec2, speed_change: f32) {
        if let Some(e) = self.get_mut(uid)
            && (e.body.tags.has(Tag::Movable) || e.body.tags.has(Tag::Magnetic))
        {
            let offset = point - e.body.pos;
            e.body.vel += offset.normalize_or_zero() * speed_change;
            if offset.length() < e.body.radius + 1.0 {
                e.body.vel *= 0.9;
            }
        }
    }

    /// A `bouncy` body comes off a surface; anything else stops against it.
    pub fn trigger_bounce(&mut self, uid: u32, normal: Vec2) {
        if let Some(e) = self.get_mut(uid) {
            e.body.vel = if e.body.tags.has(Tag::Bouncy) {
                reflect(e.body.vel, normal) * tune::RESTITUTION
            } else {
                e.body.vel - normal * e.body.vel.dot(normal).min(0.0)
            };
        }
    }

    /// Hurts anything `breakable`.
    pub fn apply_damage(&mut self, uid: u32, damage: Damage, events: &mut Vec<Event>) -> Outcome {
        let mut fx = Effects::default();
        let Some(e) = self.get_mut(uid) else {
            return Outcome::Ignored;
        };
        let body = &mut e.body;
        if !body.alive() || !body.tags.has(Tag::Breakable) {
            return Outcome::Ignored;
        }
        let amount = e.mind.resist(body, &damage);
        if amount <= 0.0 {
            let (center, radius) = (body.pos, body.radius);
            events.push(Event::Deflected { pos: center });
            // A glint off the shield, so a blocked hit reads as blocked.
            self.flashes.push(Flash::new(
                Mark::Ring {
                    center,
                    radius: radius * 1.25,
                    ink: Ink::Shimmer,
                },
                0.12,
            ));
            return Outcome::Deflected;
        }
        body.health -= amount;
        e.mind.wounded(body, &damage, &mut fx);
        events.append(&mut fx.events);
        let pos = body.pos;
        if body.health > 0.0 {
            events.push(Event::Struck { uid, pos });
            self.absorb(fx);
            return Outcome::Damaged;
        }
        e.mind.died(body, &damage, &mut fx);
        if body.tags.has(Tag::Explosive)
            && let Some(blast) = body.blast
        {
            fx.impacts.push(Impact {
                pos,
                radius: blast.radius,
                force: blast.force,
                damage: blast.damage,
                tags: body.tags,
                fuse: tune::BLAST_FUSE_SECS,
                warn: false,
                hurts_player: false,
            });
        }
        if body.respawn_secs > 0.0 {
            body.down = body.respawn_secs;
        } else {
            body.dead = true;
        }
        events.push(Event::Destroyed {
            uid,
            pos,
            foe: body.foe,
        });
        let radius = body.radius * 1.6;
        fx.flashes.push(Flash::new(
            Mark::Ring {
                center: pos,
                radius,
                ink: Ink::Blast,
            },
            0.15,
        ));
        self.absorb(fx);
        Outcome::Destroyed
    }

    /// Stuns and hurts anything `conductive`, arcing on to conductive neighbours.
    pub fn apply_shock(&mut self, uid: u32, power: f32, events: &mut Vec<Event>) {
        if !self.charge(uid) {
            return;
        }
        // Spread a ring at a time, so each body takes the shortest route's strength however
        // the bodies happen to be ordered.
        let mut ring = vec![uid];
        let mut power = power;
        while !ring.is_empty() {
            let onward = power * tune::SHOCK_FALLOFF;
            let mut next = Vec::new();
            for uid in ring {
                let Some(e) = self.get_mut(uid) else {
                    continue;
                };
                e.body.stun = e.body.stun.max(tune::SHOCK_STUN_SECS * power);
                let from = e.body.pos;
                // Neighbours are found first, as the damage may destroy this body.
                if onward >= tune::SHOCK_MIN_POWER {
                    let near: Vec<(u32, Vec2)> = self
                        .bodies()
                        .filter(|b| b.pos.distance(from) <= tune::SHOCK_RANGE)
                        .map(|b| (b.uid, b.pos))
                        .collect();
                    for (other, at) in near {
                        if self.charge(other) {
                            let mark = Mark::Line {
                                a: from,
                                b: at,
                                ink: Ink::Wire,
                            };
                            self.flashes.push(Flash::new(mark, 0.2));
                            next.push(other);
                        }
                    }
                }
                let damage = Damage {
                    amount: power,
                    side: Vec2::ZERO,
                    tags: Tags::of(&[Tag::Conductive]),
                    cause: Cause::Shock,
                };
                self.apply_damage(uid, damage, events);
            }
            ring = next;
            power = onward;
        }
    }

    /// Marks a conductive body as carrying a shock, unless it already is.
    fn charge(&mut self, uid: u32) -> bool {
        let Some(e) = self.get_mut(uid) else {
            return false;
        };
        let body = &mut e.body;
        if !body.tags.has(Tag::Conductive) || body.shock_cooldown > 0.0 {
            return false;
        }
        body.shock_cooldown = tune::SHOCK_COOLDOWN_SECS;
        true
    }

    /// Breaks shots lying across a beam or a splinter's path.
    pub fn slice_shots(&mut self, a: Vec2, b: Vec2, reach: f32, events: &mut Vec<Event>) {
        self.shots.retain(|shot| {
            let sliced =
                segments_distance(a, b, shot.prev_pos, shot.pos) <= reach + tune::SHOT_RADIUS;
            if sliced {
                events.push(Event::ShotBroken { pos: shot.pos });
            }
            !sliced
        });
    }

    /// The first solid body a moving circle reaches, skipping those listed.
    pub fn first_hit(
        &self,
        from: Vec2,
        delta: Vec2,
        radius: f32,
        skip: &[u32],
    ) -> Option<(u32, Hit)> {
        self.entities
            .iter()
            .map(|e| &e.body)
            .filter(|b| b.solid() && !skip.contains(&b.uid))
            .filter_map(|b| Some((b.uid, b.sweep(from, delta, radius)?)))
            .min_by(|a, b| a.1.t.total_cmp(&b.1.t))
    }

    fn absorb(&mut self, fx: Effects) {
        self.shots.extend(fx.shots);
        self.shards.extend(fx.shards);
        self.impacts.extend(fx.impacts);
        self.flashes.extend(fx.flashes);
        self.pickups.extend(fx.pickups);
        self.lasers.extend(fx.lasers);
    }

    /// Ground markings from behaviours, pending impacts and fading flashes.
    pub fn marks(&self, out: &mut Vec<Mark>) {
        for e in self.entities.iter().filter(|e| e.body.alive()) {
            e.mind.marks(&e.body, out);
        }
        for impact in self.impacts.iter().filter(|i| i.warn) {
            out.push(Mark::Ring {
                center: impact.pos,
                radius: impact.radius,
                ink: Ink::Warning,
            });
        }
        out.extend(self.flashes.iter().map(|f| f.mark));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        time: f32,
        arena: &mut Arena,
        nav: Option<&NavField>,
        player: &mut Player,
        shells: &mut [Shell],
        events: &mut Vec<Event>,
    ) {
        let start = events.len();
        self.near_miss_cooldown = (self.near_miss_cooldown - dt).max(0.0);
        self.lasers.clear();
        let repeat = self.seals.has(ChallengeSeal::MoreBullets);
        if !repeat {
            self.follow_ups.clear();
        }
        let entities = &self.entities;
        self.follow_ups.retain_mut(|follow| {
            if !entities
                .iter()
                .any(|e| e.body.uid == follow.owner && e.body.alive())
            {
                return false;
            }
            follow.delay -= dt;
            if follow.delay > 0.0 {
                return true;
            }
            self.shots.push(follow.shot);
            false
        });
        let fx = self.think(dt, time, arena, nav, player, shells);
        self.apply_effects(fx, arena, player, shells, events);
        self.move_bodies(dt, arena, events);
        self.collide_bodies(arena, events);
        self.touch_player(arena, player, events);
        self.step_shots(dt, arena, player, shells, events);
        self.passes.retain_mut(|p| {
            p.age += dt;
            p.age < PASS_MEMORY_SECS
        });
        self.step_shards(dt, arena, events);
        self.step_lasers(player, events);
        self.step_impacts(dt, arena, player, shells, events);
        self.step_patches(dt, arena, player, events);
        self.trample(player, events);
        if events[start..]
            .iter()
            .any(|e| matches!(e, Event::PlayerHit { .. }))
        {
            // Tells a hit apart from a shimmer at a glance.
            let mark = Mark::Ring {
                center: player.pos,
                radius: player_tune::RADIUS * 2.2,
                ink: Ink::Warning,
            };
            self.flashes.push(Flash::new(mark, 0.35));
        }
        self.flashes.retain_mut(|f| {
            f.left -= dt;
            f.left > 0.0
        });
        self.pickups.retain_mut(|p| {
            p.left -= dt;
            let taken = p.pos.distance(player.pos) <= player_tune::RADIUS + tune::PICKUP_RADIUS;
            if taken {
                player.shimmer = tune::SHIMMER_SECS;
                player.invuln = player.invuln.max(tune::SHIMMER_SECS);
                events.push(Event::Collected {
                    pos: p.pos,
                    trinket: false,
                });
            }
            !taken && p.left > 0.0
        });
        self.entities.retain(|e| !e.body.dead);
        if self.had_foes
            && !self.cleared
            && !self.entities.iter().any(|e| e.body.foe && e.body.alive())
        {
            self.cleared = true;
            // Once all foes are down together (including linked Twin Pendulums), don't revive them.
            for e in &mut self.entities {
                if e.body.foe && e.body.down > 0.0 {
                    e.body.dead = true;
                    e.body.down = 0.0;
                }
                e.mind.on_room_cleared(&mut e.body);
            }
            // Disarm all spike grates, pending blasts, lasers, and leftover hostile projectiles.
            arena.deactivate_traps();
            self.shots.retain(|s| s.friendly);
            self.follow_ups.clear();
            self.impacts.clear();
            self.lasers.clear();
            events.push(Event::RoomCleared);
        }
    }

    /// Gives every behaviour its turn.
    fn think(
        &mut self,
        dt: f32,
        time: f32,
        arena: &Arena,
        nav: Option<&NavField>,
        player: &Player,
        shells: &[Shell],
    ) -> Effects {
        let others: Vec<Seen> = self
            .entities
            .iter()
            .filter(|e| e.body.alive())
            .map(|e| (&e.body, e.mind.cue()))
            .map(|(b, cue)| Seen {
                uid: b.uid,
                kind: b.kind.clone(),
                tags: b.tags,
                pos: b.pos,
                radius: b.radius,
                ends: b.ends(),
                airborne: b.airborne,
                floor: b.floor,
                foe: b.foe,
                cue,
            })
            .collect();
        let drops: Vec<(Vec2, f32)> = self
            .entities
            .iter()
            .filter(|e| e.body.alive())
            .filter_map(|e| Some((e.body.pos, e.mind.drop_radius(&e.body)?)))
            .collect();
        let peers: Vec<Peer> = shells.iter().map(Shell::peer).collect();
        let attack_speed = 1.0 + 0.3 * f32::from(self.seals.tier(ChallengeSeal::FastAttacks));
        let repeats = self.seals.tier(ChallengeSeal::MoreBullets);
        let senses = Senses {
            dt,
            attack_dt: dt * attack_speed,
            hazards_hurt: self.seals.has(ChallengeSeal::HazardDamage),
            tempo: self.tempo.0,
            time,
            player_pos: player.pos,
            player_vel: player.vel,
            arena,
            nav,
            others: &others,
            shells: &peers,
            passes: &self.passes,
            drops: &drops,
        };
        let mut fx = Effects::default();
        for e in &mut self.entities {
            let body = &mut e.body;
            body.prev_pos = body.pos;
            body.shock_cooldown = (body.shock_cooldown - dt).max(0.0);
            body.crush_cooldown = (body.crush_cooldown - dt).max(0.0);
            body.lift = (body.lift - dt).max(0.0);
            if body.down > 0.0 {
                body.down -= dt;
                if body.down <= 0.0 {
                    body.health = body.max_health;
                }
                continue;
            }
            if body.stun > 0.0 {
                body.stun -= dt;
                body.vel *= (-tune::STUN_DRAG * dt).exp();
                e.mind.stunned(body);
            } else {
                let first = fx.shots.len();
                e.mind.step(body, &senses, &mut fx);
                if body.foe {
                    for wave in 1..=repeats {
                        self.follow_ups.extend(
                            fx.shots[first..]
                                .iter()
                                .filter(|shot| !shot.friendly)
                                .map(|&shot| FollowUp {
                                    shot,
                                    owner: body.uid,
                                    delay: 0.18 * f32::from(wave) / attack_speed,
                                }),
                        );
                    }
                }
            }
        }
        fx
    }

    fn apply_effects(
        &mut self,
        mut fx: Effects,
        arena: &Arena,
        player: &mut Player,
        shells: &mut [Shell],
        events: &mut Vec<Event>,
    ) {
        events.append(&mut fx.events);
        for from in fx.player_hits.drain(..) {
            player.hurt(from, events);
        }
        for (body, mind) in fx.spawns.drain(..) {
            self.spawn(body, mind);
        }
        for (uid, secs) in fx.stuns.drain(..) {
            if let Some(e) = self.get_mut(uid) {
                e.body.stun = e.body.stun.max(secs);
                e.body.lift = e.body.lift.max(secs);
            }
        }
        for uid in fx.falls.drain(..) {
            if let Some(e) = self.get_mut(uid)
                && e.body.alive()
            {
                e.body.dead = true;
                let (center, size) = (e.body.pos, e.body.radius);
                events.push(Event::Fell { pos: center });
                // Two rings where it went over, so it does not just vanish.
                for grow in [1.0, 1.8] {
                    let mark = Mark::Ring {
                        center,
                        radius: size * grow,
                        ink: Ink::Shimmer,
                    };
                    self.flashes.push(Flash::new(mark, 0.35));
                }
            }
        }
        for (index, factor) in fx.boosts.drain(..) {
            if let Some(shell) = shells.get_mut(index) {
                shell.vel *= factor;
                shell.overdrive = true;
            }
        }
        for (index, velocity) in fx.nudges.drain(..) {
            if let Some(shell) = shells.get_mut(index) {
                shell.vel = velocity;
            }
        }
        for (center, rim, cushion) in fx.cushions.drain(..) {
            let push = player.hold_off(center, rim, cushion);
            player.pos = shifted(arena, player.pos, push, player_tune::RADIUS);
        }
        self.absorb(fx);
    }

    fn move_bodies(&mut self, dt: f32, arena: &mut Arena, events: &mut Vec<Event>) {
        let mut bounces = Vec::new();
        let mut cracked_hits = Vec::new();
        for e in &mut self.entities {
            let body = &mut e.body;
            if !body.alive() {
                continue;
            }
            if !body.airborne && !body.floor {
                let surf = arena.surface_at(body.pos, body.radius);
                if surf.boost_vec != Vec2::ZERO && body.tags.has(Tag::Movable) {
                    body.vel += surf.boost_vec * 0.85 * dt;
                }
                if body.vel != Vec2::ZERO {
                    body.vel *= (-body.drag * surf.drag_scale * dt).exp();
                }
            } else if body.vel != Vec2::ZERO {
                body.vel *= (-body.drag * dt).exp();
            }
            if body.vel == Vec2::ZERO {
                continue;
            }
            if body.vel.length_squared() < 0.02 * 0.02 {
                body.vel = Vec2::ZERO;
                continue;
            }
            let speed = if body.foe {
                1.0 + 0.3 * f32::from(self.seals.tier(ChallengeSeal::EnemySpeed))
            } else {
                1.0
            };
            let delta = body.vel * (dt * speed);
            let heavy_speed = body.tags.has(Tag::Heavy)
                && body.vel.length_squared() > tune::CRUSH_SPEED * tune::CRUSH_SPEED;
            match arena.sweep(body.pos, delta, body.radius) {
                Some(hit) => {
                    let contact = Arena::contact_point(body.pos, delta, hit);
                    if heavy_speed
                        && let Some((_, Some(wh))) =
                            arena.sweep_projectile(body.pos, delta, body.radius)
                        && wh.kind == WallKind::Cracked
                    {
                        cracked_hits.push(wh.index);
                    }
                    body.pos = arena.hold_to_floor(body.pos, contact, body.radius);
                    bounces.push((body.uid, hit.normal));
                }
                None => body.pos += delta,
            }
            if !crate::collision::point_in_polygon(body.pos, &arena.boundary) {
                body.pos = arena.recover(body.pos, body.radius);
                body.vel = Vec2::ZERO;
            }
        }
        for wi in cracked_hits {
            if let Some(pos) = arena.damage_wall(wi, 2.0) {
                events.push(Event::WallBroken { pos });
            }
        }
        for (uid, normal) in bounces {
            self.trigger_bounce(uid, normal);
        }
    }

    /// Keeps bodies apart, passes momentum between them and lets heavy ones crush.
    fn collide_bodies(&mut self, arena: &Arena, events: &mut Vec<Event>) {
        let mut crushes = Vec::new();
        for i in 0..self.entities.len() {
            let (head, tail) = self.entities.split_at_mut(i + 1);
            let a = &mut head[i].body;
            if !a.solid() || a.airborne {
                continue;
            }
            for b in tail.iter_mut().map(|e| &mut e.body) {
                if !b.solid() || b.airborne {
                    continue;
                }
                let inv = |x: &Body| {
                    if x.tags.has(Tag::Movable) {
                        x.mass.recip()
                    } else {
                        0.0
                    }
                };
                let (ia, ib) = (inv(a), inv(b));
                if ia + ib == 0.0 {
                    continue;
                }
                let Some((normal, depth)) = overlap(a, b) else {
                    continue;
                };
                a.pos = shifted(arena, a.pos, -normal * depth * ia / (ia + ib), a.radius);
                b.pos = shifted(arena, b.pos, normal * depth * ib / (ia + ib), b.radius);
                let closing = (a.vel - b.vel).dot(normal);
                if closing <= 0.0 {
                    continue;
                }
                let (into_b, into_a) = (a.vel.dot(normal), -b.vel.dot(normal));
                let impulse = normal * closing * (1.0 + tune::RESTITUTION) / (ia + ib);
                a.vel -= impulse * ia;
                b.vel += impulse * ib;
                for (heavy, speed, victim, side) in
                    [(&*a, into_b, &*b, -normal), (&*b, into_a, &*a, normal)]
                {
                    let friendly_fire_walk = heavy.foe && victim.foe && speed < 6.0;
                    if heavy.tags.has(Tag::Heavy)
                        && speed > tune::CRUSH_SPEED
                        && !friendly_fire_walk
                        && victim.crush_cooldown <= 0.0
                    {
                        crushes.push((victim.uid, side, heavy.tags));
                    }
                }
            }
        }
        for (uid, side, tags) in crushes {
            if let Some(e) = self.get_mut(uid) {
                e.body.crush_cooldown = tune::CRUSH_COOLDOWN_SECS;
                events.push(Event::Smash { pos: e.body.pos });
            }
            let damage = Damage {
                amount: tune::CRUSH_DAMAGE,
                side,
                tags,
                cause: Cause::Crush,
            };
            self.apply_damage(uid, damage, events);
        }
    }

    fn touch_player(&mut self, arena: &Arena, player: &mut Player, events: &mut Vec<Event>) {
        let mut hurt_from = None;
        let hazards_hurt = self.seals.has(ChallengeSeal::HazardDamage);
        for e in &mut self.entities {
            let body = &mut e.body;
            if !body.solid() || body.airborne {
                continue;
            }
            let [a, b] = body.ends().unwrap_or([body.pos; 2]);
            let nearest = closest_on_segment(player.pos, a, b);
            let reach = body.radius + player_tune::RADIUS;
            let offset = player.pos - nearest;
            let distance = offset.length();
            if distance >= reach + 0.05 {
                continue;
            }
            let normal = offset.normalize_or(Vec2::Y);
            if body.hurts_on_contact() || (hazards_hurt && !body.foe) {
                hurt_from = Some(body.pos);
            }
            if distance < reach {
                let depth = reach - distance;
                let from = player.pos;
                player.pos = shifted(arena, from, normal * depth, player_tune::RADIUS);
                // With the skater's back to a wall, a loose body gives way instead.
                let left = depth - (player.pos - from).dot(normal);
                if left > 0.001 && body.tags.has(Tag::Movable) {
                    body.pos = shifted(arena, body.pos, -normal * left, body.radius);
                }
                let into = -player.vel.dot(normal);
                if into > 0.0 {
                    player.vel += normal * into;
                    // The skater can bowl light things along.
                    if body.tags.has(Tag::Movable) {
                        body.vel -= normal * into * tune::PLAYER_SHOVE / body.mass;
                    }
                }
            }
        }
        if let Some(from) = hurt_from {
            player.hurt(from, events);
        }
    }

    fn step_shots(
        &mut self,
        dt: f32,
        arena: &Arena,
        player: &mut Player,
        shells: &[Shell],
        events: &mut Vec<Event>,
    ) {
        let mut friendly_hits = Vec::new();
        let mut shots = std::mem::take(&mut self.shots);
        shots.retain_mut(|shot| {
            shot.left -= dt;
            shot.prev_pos = shot.pos;
            let delta = shot.vel * dt;
            if let Some(turn) = &mut shot.turn {
                turn.age += dt;
            }
            let met = trace::meet(
                arena,
                self.bodies().map(Blocker::from),
                shot.pos,
                delta,
                shot.friendly,
            );
            match met {
                Some(Meet::Reflect { hit, gain }) => {
                    shot.pos = Arena::contact_point(shot.pos, delta, hit);
                    shot.turn = Some(ShotTurn {
                        at: shot.pos,
                        incoming: shot.vel,
                        was_friendly: shot.friendly,
                        age: 0.0,
                    });
                    events.push(Event::ShotTurned {
                        pos: shot.pos,
                        converted: !shot.friendly,
                    });
                    shot.vel = reflect(shot.vel, hit.normal) * gain;
                    shot.friendly = true;
                    shot.bank = None;
                }
                Some(Meet::Stop { hit, wall }) => {
                    let contact = Arena::contact_point(shot.pos, delta, hit);
                    let marked = shot
                        .bank
                        .is_some_and(|mark| mark.distance(contact) <= BANK_SLACK);
                    if !(wall && marked && !shot.friendly) {
                        return false;
                    }
                    // The one bank it was marked for: still hostile, no faster.
                    shot.pos = contact;
                    shot.turn = Some(ShotTurn {
                        at: contact,
                        incoming: shot.vel,
                        was_friendly: false,
                        age: 0.0,
                    });
                    events.push(Event::ShotTurned {
                        pos: contact,
                        converted: false,
                    });
                    shot.vel = reflect(shot.vel, hit.normal);
                    shot.bank = None;
                }
                None => shot.pos += delta,
            }
            // Sliced by a moving shell.
            let sliced = shells.iter().any(|s| {
                matches!(
                    s.state,
                    ShellState::Launched | ShellState::Flying | ShellState::Recalling
                ) && segments_distance(s.prev_pos, s.pos, shot.prev_pos, shot.pos)
                    <= shell_tune::RADIUS + tune::SHOT_RADIUS
            });
            if sliced {
                events.push(Event::ShotBroken { pos: shot.pos });
                return false;
            }
            if shot.friendly {
                let struck = self.bodies().find(|b| {
                    b.solid() && b.foe && b.pos.distance_squared(shot.pos) <= b.radius * b.radius
                });
                if let Some(body) = struck {
                    friendly_hits.push((body.uid, (shot.prev_pos - body.pos).normalize_or_zero()));
                    return false;
                }
            }
            if !player.rolling()
                && (!shot.friendly || self.seals.has(ChallengeSeal::HazardDamage))
                && shot.pos.distance_squared(player.pos)
                    <= (player_tune::RADIUS + tune::SHOT_RADIUS).powi(2)
            {
                player.hurt(shot.prev_pos, events);
                return false;
            } else if !shot.friendly
                && player.dash_left > 0.0
                && !shot.near_missed
                && closest_on_segment(player.pos, shot.prev_pos, shot.pos)
                    .distance_squared(player.pos)
                    <= (player_tune::RADIUS + tune::SHOT_RADIUS + NEAR_MISS_MARGIN).powi(2)
            {
                shot.near_missed = true;
                // A roll is protection enough by itself.
                if !player.rolls {
                    player.grace = player.grace.max(tune::NEAR_MISS_GRACE_SECS);
                }
                events.push(Event::NearMiss { pos: player.pos });
            }
            shot.left > 0.0
        });
        self.shots = shots;
        for (uid, side) in friendly_hits {
            let pos = self.get(uid).map_or(Vec2::ZERO, |e| e.body.pos);
            let damage = Damage {
                amount: 1.0,
                side,
                tags: Tags::default(),
                cause: Cause::Shot,
            };
            if self.apply_damage(uid, damage, events) == Outcome::Destroyed {
                events.push(Event::ReflectedKill { pos });
            }
        }
    }

    fn step_shards(&mut self, dt: f32, arena: &Arena, events: &mut Vec<Event>) {
        let mut shards = std::mem::take(&mut self.shards);
        shards.retain_mut(|shard| {
            shard.left -= dt;
            shard.prev_pos = shard.pos;
            let delta = shard.vel * dt;
            let wall = arena.sweep_projectile(shard.pos, delta, tune::SHARD_RADIUS);
            let body = self
                .first_hit(shard.pos, delta, tune::SHARD_RADIUS, &shard.touched)
                .filter(|&(_, hit)| wall.is_none_or(|(w, _)| hit.t < w.t));
            if let Some((uid, hit)) = body {
                shard.touched.push(uid);
                let damage = Damage {
                    amount: shard.damage,
                    side: hit.normal,
                    tags: shard.tags,
                    cause: Cause::Shard,
                };
                match self.apply_damage(uid, damage, events) {
                    Outcome::Destroyed | Outcome::Damaged => shard.pos += delta,
                    Outcome::Ignored | Outcome::Deflected => {
                        shard.pos = Arena::contact_point(shard.pos, delta, hit);
                        shard.vel = reflect(shard.vel, hit.normal);
                    }
                }
            } else if let Some((hit, _)) = wall {
                shard.pos = Arena::contact_point(shard.pos, delta, hit);
                shard.vel = reflect(shard.vel, hit.normal);
            } else {
                shard.pos += delta;
            }
            self.slice_shots(shard.prev_pos, shard.pos, tune::SHARD_RADIUS, events);
            shard.left > 0.0
        });
        self.shards.append(&mut shards);
    }

    fn step_impacts(
        &mut self,
        dt: f32,
        arena: &mut Arena,
        player: &mut Player,
        shells: &mut [Shell],
        events: &mut Vec<Event>,
    ) {
        if self.impacts.is_empty() {
            return;
        }
        let mut any_due = false;
        for impact in &mut self.impacts {
            impact.fuse -= dt;
            if impact.fuse <= 0.0 {
                any_due = true;
            }
        }
        if !any_due {
            return;
        }
        // Taken out first: a chain reaction adds new impacts while these resolve.
        let (due, waiting) = std::mem::take(&mut self.impacts)
            .into_iter()
            .partition::<Vec<_>, _>(|i| i.fuse <= 0.0);
        self.impacts = waiting;
        for impact in due {
            for pos in
                arena.damage_walls_in_radius(impact.pos, impact.radius, impact.damage.max(2.0))
            {
                events.push(Event::WallBroken { pos });
            }
            events.push(Event::Blast {
                pos: impact.pos,
                radius: impact.radius,
            });
            self.flashes.push(Flash::new(
                Mark::Ring {
                    center: impact.pos,
                    radius: impact.radius,
                    ink: Ink::Blast,
                },
                0.25,
            ));
            let caught: Vec<(u32, Vec2)> = self
                .bodies()
                .filter(|b| b.solid() && b.pos.distance(impact.pos) <= impact.radius + b.radius)
                .map(|b| (b.uid, b.pos - impact.pos))
                .collect();
            for (uid, offset) in caught {
                self.apply_force(uid, offset.normalize_or(Vec2::X) * impact.force);
                let damage = Damage {
                    amount: impact.damage,
                    side: -offset.normalize_or_zero(),
                    tags: impact.tags,
                    cause: Cause::Blast,
                };
                self.apply_damage(uid, damage, events);
            }
            self.push_loose(impact.pos, impact.radius, impact.force, player, shells);
            props::burst(&mut self.props, impact.pos, impact.radius, events);
            if (impact.hurts_player || self.seals.has(ChallengeSeal::HazardDamage))
                && player.pos.distance(impact.pos) <= impact.radius + player_tune::RADIUS * 0.4
            {
                player.hurt(impact.pos, events);
            }
        }
    }

    /// Shoves the skater and resting shells away from a point and clears hostile shots.
    pub fn push_loose(
        &mut self,
        center: Vec2,
        radius: f32,
        force: f32,
        player: &mut Player,
        shells: &mut [Shell],
    ) {
        let offset = player.pos - center;
        if offset.length() <= radius {
            player.vel += offset.normalize_or_zero() * force * tune::PLAYER_BLAST_SHARE;
        }
        for shell in shells.iter_mut().filter(|s| s.state == ShellState::Sitting) {
            let offset = shell.pos - center;
            if offset.length() <= radius {
                shell.vel = offset.normalize_or(Vec2::X) * force;
            }
        }
        self.shots
            .retain(|s| s.friendly || s.pos.distance(center) > radius);
    }

    fn step_lasers(&mut self, player: &mut Player, events: &mut Vec<Event>) {
        if self.lasers.is_empty() {
            return;
        }
        let mut ignited = Vec::new();
        for seg in &self.lasers {
            if !seg.hot {
                continue;
            }
            let beam_dist = closest_on_segment(player.pos, seg.a, seg.b).distance(player.pos);
            if player.dash_left <= 0.0 && beam_dist <= player_tune::RADIUS + 0.16 {
                player.hurt(seg.a, events);
            } else if player.dash_left > 0.0
                && self.near_miss_cooldown <= 0.0
                && beam_dist <= player_tune::RADIUS + 0.16 + NEAR_MISS_MARGIN
            {
                self.near_miss_cooldown = NEAR_MISS_COOLDOWN_SECS;
                // A roll is protection enough by itself.
                if !player.rolls {
                    player.grace = player.grace.max(tune::NEAR_MISS_GRACE_SECS);
                }
                events.push(Event::NearMiss { pos: player.pos });
            }
            for e in &self.entities {
                let b = &e.body;
                if b.solid()
                    && b.tags.has(Tag::Explosive)
                    && b.tags.has(Tag::Breakable)
                    && closest_on_segment(b.pos, seg.a, seg.b).distance(b.pos) <= b.radius + 0.18
                {
                    ignited.push(b.uid);
                }
            }
        }
        for uid in ignited {
            let damage = Damage {
                amount: 2.0,
                side: Vec2::Y,
                tags: Tags::default(),
                cause: Cause::Beam,
            };
            self.apply_damage(uid, damage, events);
        }
    }

    /// Clutter gives way to anything quick that crosses it. Shells are seen to by the game,
    /// which moves them after this.
    fn trample(&mut self, player: &Player, events: &mut Vec<Event>) {
        if self.props.is_empty() {
            return;
        }
        let props = &mut self.props;
        if player.vel.length() >= SKATER_BREAK_SPEED {
            let reach = player_tune::RADIUS * 0.8;
            props::shatter(props, player.prev_pos, player.pos, reach, events);
        }
        for body in self.entities.iter().map(|e| &e.body) {
            if body.solid() && !body.airborne && body.vel.length() >= BODY_BREAK_SPEED {
                props::shatter(props, body.prev_pos, body.pos, body.radius, events);
            }
        }
        for shot in &self.shots {
            props::shatter(props, shot.prev_pos, shot.pos, tune::SHOT_RADIUS, events);
        }
        for shard in &self.shards {
            props::shatter(props, shard.prev_pos, shard.pos, tune::SHARD_RADIUS, events);
        }
        for beam in self.lasers.iter().filter(|l| l.hot) {
            props::shatter(props, beam.a, beam.b, 0.16, events);
        }
    }

    fn step_patches(
        &mut self,
        dt: f32,
        arena: &mut Arena,
        player: &mut Player,
        events: &mut Vec<Event>,
    ) {
        if arena.patches.is_empty() || self.cleared {
            return;
        }
        let mut actors: Vec<Vec2> = self
            .bodies()
            .filter(|b| !b.airborne && !b.floor)
            .map(|b| b.pos)
            .collect();
        actors.push(player.pos);
        let erupted = arena.step_patches(dt, &actors);
        for idx in erupted {
            let patch = arena.patches[idx];
            events.push(Event::TrapTriggered { pos: patch.center });
            let victims: Vec<u32> = self
                .bodies()
                .filter(|b| !b.airborne && !b.floor && patch.contains(b.pos, b.radius * 0.6))
                .map(|b| b.uid)
                .collect();
            for uid in victims {
                let damage = Damage {
                    amount: SPIKE_DAMAGE,
                    side: Vec2::Y,
                    tags: Tags::default(),
                    cause: Cause::Blast,
                };
                self.apply_damage(uid, damage, events);
                self.apply_force(uid, Vec2::ZERO);
            }
            if patch.contains(player.pos, player_tune::RADIUS * 0.5) && player.dash_left <= 0.0 {
                player.hurt(patch.center, events);
            }
        }
    }
}

/// Direction from `a` to `b` and how far two solid bodies overlap.
fn overlap(a: &Body, b: &Body) -> Option<(Vec2, f32)> {
    let reach = a.radius + b.radius;
    let (from, to) = match (a.ends(), b.ends()) {
        (Some([p, q]), _) => (closest_on_segment(b.pos, p, q), b.pos),
        (_, Some([p, q])) => (a.pos, closest_on_segment(a.pos, p, q)),
        _ => (a.pos, b.pos),
    };
    let offset = to - from;
    let dist_sq = offset.length_squared();
    if dist_sq >= reach * reach {
        return None;
    }
    let distance = dist_sq.sqrt();
    Some((offset.normalize_or(Vec2::X), reach - distance))
}

/// `pos` moved by `push`, stopping at walls.
fn shifted(arena: &Arena, pos: Vec2, push: Vec2, radius: f32) -> Vec2 {
    let mut velocity = push;
    arena.slide(pos, &mut velocity, 1.0, radius)
}
