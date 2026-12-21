//! The Prism Weaver: it stands a mirror panel between itself and the skater's side of the
//! floor and fires a fan past it. Line it up and the middle bolt comes straight back, which
//! grounds it. Below half health the panel moves between two marked sockets.

use glam::Vec2;

use crate::arena::Arena;
use crate::behaviors::enemies::{closing, navigate};
use crate::collision::reflect;
use crate::content::{Look, Tag};
use crate::entity::{
    Behavior, Body, Cause, Cue, Damage, Effects, Ink, Mark, Poise, Senses, Tags, steer,
};
use crate::game::{Attack, Event};
use crate::registry::Reader;
use crate::trace::{self, Blocker, Meet};
use crate::tuning::{combat, player as player_tune, world as tune};
use crate::world::{Shot, ShotKind};

/// The end of the aim, in which nothing turns and the way back is shown.
const LOCK_SECS: f32 = 0.35;
/// How long a returned bolt keeps it down.
const GROUNDED_SECS: f32 = 1.5;
/// How long the next socket is shown before the panel moves to it.
const SHOW_SECS: f32 = 0.8;
const PANEL_HALF: f32 = 1.5;
const PANEL_THICK: f32 = 0.15;
const PANEL_GLAZE: [u8; 3] = [0xBF, 0xF3, 0xFF];
/// How far behind the panel the skater has to be able to stand.
const AIMING_DEPTH: f32 = 2.5;
/// The closest it can be to the panel and still use it.
const NEAREST_PANEL: f32 = 4.0;
const MUZZLE: f32 = 0.35;
const FAN_DEG: [f32; 7] = [-42.0, -28.0, -14.0, 0.0, 14.0, 28.0, 42.0];
const WIDE_DEG: [f32; 9] = [-52.0, -39.0, -26.0, -13.0, 0.0, 13.0, 26.0, 39.0, 52.0];

#[derive(Debug, Clone, Copy)]
enum Stance {
    Drift { wait: f32 },
    Aim { left: f32, dir: Vec2 },
    Grounded { left: f32 },
}

#[derive(Debug)]
pub struct PrismWeaver {
    telegraph: f32,
    shot_speed: f32,
    cooldown: f32,
    stance: Stance,
    drift_phase: f32,
    /// The two places its panel can stand, and which it is at. None where the room has no
    /// open space for them.
    sockets: Option<[Vec2; 2]>,
    socket: usize,
    /// Which way the panel's mirror face looks.
    normal: Vec2,
    planted: bool,
    /// Time until the panel moves to the other socket.
    moving: Option<f32>,
    /// This aim has a clear way back off the panel.
    uses_panel: bool,
    /// Each bolt's first leg, and the middle one's way back off the panel.
    lanes: Vec<(Vec2, Vec2)>,
    back: Option<(Vec2, Vec2)>,
}

/// Two open spots near the middle of the room, well apart, each with space for the panel.
fn sockets(arena: &Arena) -> Option<[Vec2; 2]> {
    let centre = arena.center();
    let open: Vec<Vec2> = [4.5_f32, 6.5, 3.0]
        .into_iter()
        .flat_map(|ring| {
            [180.0_f32, 0.0, 135.0, 45.0, 225.0, 315.0, 90.0, 270.0]
                .into_iter()
                .map(move |deg| centre + Vec2::from_angle(deg.to_radians()) * ring)
        })
        .filter(|&p| arena.is_free(p, PANEL_HALF + 0.3))
        .collect();
    open.iter().find_map(|&a| {
        open.iter()
            .find(|b| a.distance(**b) >= 6.0)
            .map(|&b| [a, b])
    })
}

impl PrismWeaver {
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
            stance: Stance::Drift {
                wait: cooldown * 0.45 + SHOW_SECS,
            },
            drift_phase: 0.0,
            sockets: None,
            socket: 0,
            normal: Vec2::Y,
            planted: false,
            moving: None,
            uses_panel: false,
            lanes: Vec::new(),
            back: None,
        })
    }

    fn panel_at(&self) -> Option<Vec2> {
        self.sockets.map(|s| s[self.socket])
    }

    fn enraged(body: &Body) -> bool {
        body.health <= body.max_health * 0.5
    }

    fn spread(body: &Body) -> &'static [f32] {
        if Self::enraged(body) {
            &WIDE_DEG
        } else {
            &FAN_DEG
        }
    }

    fn panel(owner: u32, at: Vec2, facing: Vec2) -> (Body, Box<dyn Behavior>) {
        let mut body = Body::new("weaver_mirror", at, PANEL_THICK);
        body.half_length = PANEL_HALF;
        body.tags = Tags::of(&[Tag::Reflector]);
        body.look = Look::Mirror;
        body.color = Some(PANEL_GLAZE);
        body.facing = facing;
        (body, Box::new(WeaverPanel { owner }))
    }

    /// Whether the panel can send a bolt back: a clear line to it, and somewhere past it for
    /// the skater to stand.
    fn way_back(body: &Body, senses: &Senses, panel: Vec2) -> bool {
        let out = panel - body.pos;
        let spot = panel + out.normalize_or(Vec2::X) * AIMING_DEPTH;
        out.length() >= NEAREST_PANEL
            && senses
                .arena
                .sweep_projectile(body.pos, out, tune::SHOT_RADIUS)
                .is_none()
            && senses.arena.is_free(spot, player_tune::RADIUS + 0.2)
    }

    /// Where each bolt of a fan aimed along `dir` would go.
    fn trace(&mut self, body: &Body, senses: &Senses, dir: Vec2) {
        let blockers: Vec<Blocker> = senses
            .others
            .iter()
            .filter(|o| o.uid != body.uid)
            .map(Blocker::from)
            .collect();
        self.lanes.clear();
        for &deg in Self::spread(body) {
            let dir = Vec2::from_angle(deg.to_radians()).rotate(dir);
            let from = body.pos + dir * (body.radius + MUZZLE);
            let end = trace::lane_end(senses.arena, blockers.iter().copied(), from, dir);
            self.lanes.push((from, end));
        }
        // The middle bolt's way back, if it meets a mirror first.
        let from = body.pos + dir * (body.radius + MUZZLE);
        let delta = dir * 60.0;
        self.back = match trace::meet(senses.arena, blockers.iter().copied(), from, delta, false) {
            Some(Meet::Reflect { hit, .. }) => {
                let contact = Arena::contact_point(from, delta, hit);
                let onward = reflect(dir, hit.normal);
                let mut end =
                    trace::lane_end(senses.arena, blockers.iter().copied(), contact, onward);
                // It stops in the Weaver if it comes home.
                let along = (body.pos - contact).dot(onward);
                if along > 0.0 && (contact + onward * along).distance(body.pos) < body.radius {
                    end = contact + onward * (along - body.radius).max(0.0);
                }
                Some((contact, end))
            }
            _ => None,
        };
    }
}

impl Behavior for PrismWeaver {
    fn step(&mut self, body: &mut Body, senses: &Senses, fx: &mut Effects) {
        if !self.planted {
            self.planted = true;
            self.sockets = sockets(senses.arena);
            if let Some(at) = self.panel_at() {
                self.normal = (body.pos - at).normalize_or(Vec2::NEG_Y);
                fx.spawns.push(Self::panel(body.uid, at, self.normal));
            }
        }
        if let Some(left) = self.moving {
            let left = left - senses.dt;
            self.moving = (left > 0.0).then_some(left);
            if left <= 0.0 {
                self.socket = 1 - self.socket;
            }
        }
        let enraged = Self::enraged(body);
        let to_player = senses.player_pos - body.pos;
        let dist = to_player.length().max(0.01);
        let radial = to_player / dist;
        match self.stance {
            Stance::Drift { wait } => {
                body.contact = true;
                self.drift_phase += senses.dt * if enraged { 1.05 } else { 0.78 };
                let strafe = radial.perp() * self.drift_phase.sin().signum();
                let pull = ((dist - 11.0) / 4.0).clamp(-1.0, 1.0);
                let goal = (strafe * 0.85 + radial * pull).normalize_or(strafe);
                let wish = navigate(body, senses, goal, if enraged { 5.8 } else { 5.0 });
                steer(body, wish, 6.4, senses.dt);
                body.facing = radial;
                let wait = wait - senses.attack_dt * senses.tempo;
                // The panel is planted before any aim begins.
                if wait > 0.0 || self.moving.is_some() {
                    self.stance = Stance::Drift { wait };
                    return;
                }
                self.uses_panel = false;
                if let Some(at) = self.panel_at() {
                    self.normal = (body.pos - at).normalize_or(self.normal);
                    self.uses_panel = Self::way_back(body, senses, at);
                }
                self.stance = Stance::Aim {
                    left: self.telegraph,
                    dir: radial,
                };
                self.trace(body, senses, radial);
            }
            Stance::Aim { left, mut dir } => {
                steer(body, Vec2::ZERO, 14.0, senses.dt);
                let was = left;
                let left = left - senses.attack_dt;
                if left > LOCK_SECS {
                    dir = radial;
                    body.facing = radial;
                }
                if was > LOCK_SECS && left <= LOCK_SECS {
                    fx.events.push(Event::Committed {
                        uid: body.uid,
                        pos: body.pos,
                    });
                }
                self.trace(body, senses, dir);
                if left > 0.0 {
                    self.stance = Stance::Aim { left, dir };
                    return;
                }
                let speed = self.shot_speed * if enraged { 1.08 } else { 1.0 };
                for &deg in Self::spread(body) {
                    let dir = Vec2::from_angle(deg.to_radians()).rotate(dir);
                    let muzzle = body.pos + dir * (body.radius + MUZZLE);
                    fx.shots
                        .push(Shot::with_kind(muzzle, dir * speed, ShotKind::Prism));
                }
                fx.events.push(Event::Attacked {
                    uid: body.uid,
                    pos: body.pos,
                    attack: Attack::Chimes,
                });
                if enraged && self.sockets.is_some() {
                    self.moving = Some(SHOW_SECS);
                }
                self.stance = Stance::Drift {
                    wait: self.cooldown * if enraged { 0.78 } else { 1.0 },
                };
            }
            Stance::Grounded { left } => {
                steer(body, Vec2::ZERO, 14.0, senses.dt);
                body.contact = false;
                let left = left - senses.attack_dt;
                self.stance = if left > 0.0 {
                    Stance::Grounded { left }
                } else {
                    Stance::Drift {
                        wait: self.cooldown,
                    }
                };
            }
        }
    }

    fn stunned(&mut self, _body: &mut Body) {
        if matches!(self.stance, Stance::Aim { .. }) {
            self.stance = Stance::Drift {
                wait: self.cooldown * 0.5,
            };
        }
    }

    /// Its own bolt come home: the next volley is lost and it sinks.
    fn wounded(&mut self, body: &mut Body, damage: &Damage, fx: &mut Effects) {
        if damage.cause == Cause::Shot {
            self.stance = Stance::Grounded {
                left: GROUNDED_SECS,
            };
            body.contact = false;
            fx.events.push(Event::Smash { pos: body.pos });
        }
    }

    fn cue(&self) -> Option<Cue> {
        Some(Cue {
            step: 0,
            left: 0.0,
            ends: [self.panel_at()?, self.normal],
        })
    }

    fn poise(&self) -> Poise {
        Poise {
            set_down: matches!(self.stance, Stance::Grounded { .. }),
            ..Poise::default()
        }
    }

    fn marks(&self, body: &Body, out: &mut Vec<Mark>) {
        if let Some(places) = self.sockets {
            for at in places {
                out.push(Mark::Ring {
                    center: at,
                    radius: 0.55,
                    ink: Ink::Field,
                });
            }
            if self.moving.is_some() {
                // Where it is about to stand.
                let next = places[1 - self.socket];
                let arm = (body.pos - next).normalize_or(Vec2::Y).perp() * PANEL_HALF;
                out.push(Mark::Line {
                    a: next - arm,
                    b: next + arm,
                    ink: Ink::Telegraph,
                });
                out.push(Mark::Ring {
                    center: next,
                    radius: 1.0,
                    ink: Ink::Telegraph,
                });
            }
        }
        let Stance::Aim { left, dir } = self.stance else {
            return;
        };
        let locked = left <= LOCK_SECS;
        out.extend(self.lanes.iter().map(|&(a, b)| Mark::Lane { a, b, locked }));
        let shut = (self.telegraph - left) / (self.telegraph - LOCK_SECS);
        out.push(Mark::Brackets {
            at: body.pos + dir * (body.radius + MUZZLE),
            dir,
            gap: closing(shut, 1.1, 0.22),
        });
        if let Some(at) = self.panel_at().filter(|_| self.uses_panel) {
            out.push(Mark::Chevron {
                at: at + self.normal * 0.9,
                dir: self.normal,
            });
        }
        if let Some((a, b)) = self.back.filter(|_| locked) {
            out.push(Mark::Return { a, b });
        }
    }
}

/// The mirror it stands up. It goes where its Weaver says and nothing breaks it.
#[derive(Debug)]
struct WeaverPanel {
    owner: u32,
}

impl Behavior for WeaverPanel {
    fn step(&mut self, body: &mut Body, senses: &Senses, _fx: &mut Effects) {
        let Some(owner) = senses.others.iter().find(|o| o.uid == self.owner) else {
            body.dead = true;
            return;
        };
        if let Some(cue) = owner.cue {
            let [at, normal] = cue.ends;
            body.pos = at;
            body.prev_pos = at;
            body.facing = normal;
        }
    }

    fn on_room_cleared(&mut self, body: &mut Body) {
        body.dead = true;
    }
}
