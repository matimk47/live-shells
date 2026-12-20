//! A clearing's static geometry, typed walls, interactive ground patches, and movement queries.

use glam::Vec2;

use crate::collision::{Hit, closest_on_segment, point_in_polygon, sweep_capsule, sweep_circle};
use crate::content::{
    GroundPatch, Obstacle, PatchKind, PillarLook, ShapeDefinition, WallKind, WallLook,
};

/// Half the thickness of free-standing wall obstacles.
pub const WALL_HALF_THICKNESS: f32 = 0.3;
/// Starting hit points for destructible `Cracked` walls.
pub const CRACKED_WALL_HP: f32 = 2.0;
/// Spike trap timing constants.
pub const SPIKE_ARM_SECS: f32 = 0.65;
pub const SPIKE_ACTIVE_SECS: f32 = 0.42;
pub const SPIKE_COOLDOWN_SECS: f32 = 2.2;
pub const SPIKE_DAMAGE: f32 = 2.0;

/// Gap left after a contact so the next sweep does not start inside the surface.
const SKIN: f32 = 1e-3;

/// One wall segment with its architectural/interaction material and destructible HP.
#[derive(Debug, Clone, Copy)]
pub struct WallSeg {
    pub seg: [Vec2; 2],
    pub kind: WallKind,
    pub look: WallLook,
    pub hp: f32,
    pub max_hp: f32,
    pub alive: bool,
}

impl WallSeg {
    pub fn new(a: Vec2, b: Vec2, kind: WallKind) -> Self {
        let hp = if kind == WallKind::Cracked {
            CRACKED_WALL_HP
        } else {
            f32::INFINITY
        };
        Self {
            seg: [a, b],
            kind,
            look: WallLook::default(),
            hp,
            max_hp: hp,
            alive: true,
        }
    }

    pub fn mid(&self) -> Vec2 {
        (self.seg[0] + self.seg[1]) * 0.5
    }
}

/// Information returned when a projectile hits a free-standing wall segment.
#[derive(Debug, Clone, Copy)]
pub struct WallHit {
    pub index: usize,
    pub kind: WallKind,
    pub hit: Hit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpikePhase {
    Idle,
    Armed,
    Active,
    Cooldown,
    Disabled,
}

/// Runtime state of one interactive floor patch (`Ice`, `Tar`, `Boost`, `Spike`).
#[derive(Debug, Clone, Copy)]
pub struct FloorPatch {
    pub kind: PatchKind,
    pub center: Vec2,
    pub half: Vec2,
    pub rot_rad: f32,
    /// Unit push direction for `Boost` strips.
    pub dir: Vec2,
    pub phase: SpikePhase,
    pub timer: f32,
    /// Set to `true` on the exact fixed tick when a spike erupts.
    pub erupted: bool,
}

impl FloorPatch {
    pub fn from_def(def: &GroundPatch) -> Self {
        let dir = def
            .dir
            .map(|(x, y)| Vec2::new(x, y).normalize_or(Vec2::NEG_Y))
            .unwrap_or(Vec2::NEG_Y);
        Self {
            kind: def.kind,
            center: Vec2::from(def.center),
            half: Vec2::from(def.half),
            rot_rad: def.rotation_deg.to_radians(),
            dir,
            phase: SpikePhase::Idle,
            timer: 0.0,
            erupted: false,
        }
    }

    /// True when `pos` (with optional circle padding) sits inside this patch's oriented box.
    pub fn contains(&self, pos: Vec2, pad: f32) -> bool {
        let local = Vec2::from_angle(-self.rot_rad).rotate(pos - self.center);
        local.x.abs() <= self.half.x + pad && local.y.abs() <= self.half.y + pad
    }
}

/// Combined surface modifier experienced by a grounded body at a point.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceMod {
    pub speed_scale: f32,
    pub accel_scale: f32,
    pub drag_scale: f32,
    pub boost_vec: Vec2,
    pub on_ice: bool,
    pub on_tar: bool,
}

impl Default for SurfaceMod {
    fn default() -> Self {
        Self {
            speed_scale: 1.0,
            accel_scale: 1.0,
            drag_scale: 1.0,
            boost_vec: Vec2::ZERO,
            on_ice: false,
            on_tar: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Arena {
    pub boundary: Vec<Vec2>,
    pub pillars: Vec<(Vec2, f32)>,
    /// How each of `pillars` is dressed. Missing entries are plain columns.
    pub pillar_looks: Vec<PillarLook>,
    pub walls: Vec<WallSeg>,
    pub patches: Vec<FloorPatch>,
    /// Incremented whenever a destructible wall shatters so views and pathfinding rebuild.
    pub version: u32,
}

impl Arena {
    pub fn from_shape(shape: &ShapeDefinition) -> Self {
        let mut arena = Self {
            boundary: shape.boundary.iter().copied().map(Vec2::from).collect(),
            patches: shape.patches.iter().map(FloorPatch::from_def).collect(),
            ..Self::default()
        };
        for obstacle in &shape.obstacles {
            match obstacle {
                Obstacle::Pillar {
                    center,
                    radius,
                    look,
                } => {
                    arena.pillars.push((Vec2::from(*center), *radius));
                    arena.pillar_looks.push(*look);
                }
                Obstacle::Wall { points, kind, look } => {
                    for pair in points.windows(2) {
                        let mut wall =
                            WallSeg::new(Vec2::from(pair[0]), Vec2::from(pair[1]), *kind);
                        wall.look = *look;
                        arena.walls.push(wall);
                    }
                }
            }
        }
        arena
    }

    /// The outline's edges.
    pub fn edges(&self) -> impl Iterator<Item = [Vec2; 2]> + '_ {
        let n = self.boundary.len();
        (0..n).map(move |i| [self.boundary[i], self.boundary[(i + 1) % n]])
    }

    /// Corners of the outline's bounding box.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        self.boundary
            .iter()
            .copied()
            .map(|p| (p, p))
            .reduce(|(min, max), (p, _)| (min.min(p), max.max(p)))
            .unwrap_or_default()
    }

    /// Centre of the outline's bounding box.
    pub fn center(&self) -> Vec2 {
        let (min, max) = self.bounds();
        (min + max) / 2.0
    }

    /// Active wall segments (skipping shattered `Cracked` walls).
    pub fn active_walls(&self) -> impl Iterator<Item = (usize, &WallSeg)> + '_ {
        self.walls.iter().enumerate().filter(|(_, w)| w.alive)
    }

    /// First contact of a solid circle (blocks all alive walls including `Grate`).
    pub fn sweep(&self, from: Vec2, delta: Vec2, radius: f32) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let to = from + delta;
        let m_min = from.min(to);
        let m_max = from.max(to);
        for [a, b] in self.edges() {
            if let Some(hit) = sweep_capsule(from, delta, a, b, radius) {
                best = Hit::earliest(best, Some(hit));
            }
        }
        let wall_r = radius + WALL_HALF_THICKNESS;
        for wall in &self.walls {
            if !wall.alive {
                continue;
            }
            if let Some(hit) = sweep_capsule(from, delta, wall.seg[0], wall.seg[1], wall_r) {
                best = Hit::earliest(best, Some(hit));
            }
        }
        for &(c, r) in &self.pillars {
            let pr = radius + r;
            if m_max.x + pr < c.x || m_min.x - pr > c.x || m_max.y + pr < c.y || m_min.y - pr > c.y
            {
                continue;
            }
            if let Some(hit) = sweep_circle(from, delta, c, pr) {
                best = Hit::earliest(best, Some(hit));
            }
        }
        best
    }

    /// First contact for projectiles/shells/sightlines (passes straight through `Grate` walls).
    /// Returns the hit and optional `WallHit` if it struck a free-standing wall segment.
    pub fn sweep_projectile(
        &self,
        from: Vec2,
        delta: Vec2,
        radius: f32,
    ) -> Option<(Hit, Option<WallHit>)> {
        let mut best: Option<(Hit, Option<WallHit>)> = None;
        let to = from + delta;
        let m_min = from.min(to);
        let m_max = from.max(to);
        for [a, b] in self.edges() {
            if let Some(hit) = sweep_capsule(from, delta, a, b, radius)
                && best.is_none_or(|(b, _)| hit.t < b.t)
            {
                best = Some((hit, None));
            }
        }
        let wall_r = radius + WALL_HALF_THICKNESS;
        for (index, wall) in self.walls.iter().enumerate() {
            if !wall.alive || wall.kind == WallKind::Grate {
                continue;
            }
            if let Some(hit) = sweep_capsule(from, delta, wall.seg[0], wall.seg[1], wall_r)
                && best.is_none_or(|(b, _)| hit.t < b.t)
            {
                best = Some((
                    hit,
                    Some(WallHit {
                        index,
                        kind: wall.kind,
                        hit,
                    }),
                ));
            }
        }
        for &(c, r) in &self.pillars {
            let pr = radius + r;
            if m_max.x + pr < c.x || m_min.x - pr > c.x || m_max.y + pr < c.y || m_min.y - pr > c.y
            {
                continue;
            }
            if let Some(hit) = sweep_circle(from, delta, c, pr)
                && best.is_none_or(|(b, _)| hit.t < b.t)
            {
                best = Some((hit, None));
            }
        }
        best
    }

    /// Damages a destructible (`Cracked`) wall. Returns its midpoint if it shattered this hit.
    pub fn damage_wall(&mut self, index: usize, amount: f32) -> Option<Vec2> {
        let wall = self.walls.get_mut(index)?;
        if !wall.alive || wall.kind != WallKind::Cracked {
            return None;
        }
        wall.hp -= amount;
        if wall.hp <= 0.0 {
            wall.alive = false;
            self.version = self.version.wrapping_add(1);
            return Some(wall.mid());
        }
        self.version = self.version.wrapping_add(1);
        None
    }

    /// Applies explosive damage to any `Cracked` wall overlapping `center` + `radius`.
    pub fn damage_walls_in_radius(&mut self, center: Vec2, radius: f32, amount: f32) -> Vec<Vec2> {
        let mut broken = Vec::new();
        for i in 0..self.walls.len() {
            let wall = self.walls[i];
            if !wall.alive || wall.kind != WallKind::Cracked {
                continue;
            }
            let near = closest_on_segment(center, wall.seg[0], wall.seg[1]);
            let reach = radius + WALL_HALF_THICKNESS;
            if near.distance_squared(center) <= reach * reach
                && let Some(pos) = self.damage_wall(i, amount)
            {
                broken.push(pos);
            }
        }
        broken
    }

    /// Evaluates combined surface physics modifiers (`Ice`, `Tar`, `Boost`) at `pos`.
    pub fn surface_at(&self, pos: Vec2, radius: f32) -> SurfaceMod {
        let mut out = SurfaceMod::default();
        for patch in &self.patches {
            if !patch.contains(pos, radius * 0.45) {
                continue;
            }
            match patch.kind {
                PatchKind::Ice => {
                    out.on_ice = true;
                    out.speed_scale = out.speed_scale.max(1.22);
                    out.accel_scale = out.accel_scale.min(0.24);
                    out.drag_scale = out.drag_scale.min(0.14);
                }
                PatchKind::Tar => {
                    out.on_tar = true;
                    out.speed_scale = out.speed_scale.min(0.52);
                    out.drag_scale = out.drag_scale.max(2.6);
                }
                PatchKind::Boost => {
                    out.boost_vec += patch.dir * 26.0;
                    out.speed_scale = out.speed_scale.max(1.38);
                }
                PatchKind::Spike => {}
            }
        }
        out
    }

    /// Disarms every spike trap cleanly when the clearing is finished.
    pub fn deactivate_traps(&mut self) {
        for patch in &mut self.patches {
            if patch.kind == PatchKind::Spike {
                patch.phase = SpikePhase::Disabled;
                patch.timer = 0.0;
                patch.erupted = false;
            }
        }
    }

    /// Advances spike floor traps and returns the indices of any that erupted this tick.
    pub fn step_patches(&mut self, dt: f32, actors: &[Vec2]) -> Vec<usize> {
        let mut erupted = Vec::new();
        for (i, patch) in self.patches.iter_mut().enumerate() {
            patch.erupted = false;
            if patch.kind != PatchKind::Spike || patch.phase == SpikePhase::Disabled {
                continue;
            }
            match patch.phase {
                SpikePhase::Idle => {
                    if actors.iter().any(|&p| patch.contains(p, 0.35)) {
                        patch.phase = SpikePhase::Armed;
                        patch.timer = SPIKE_ARM_SECS;
                    }
                }
                SpikePhase::Armed => {
                    patch.timer -= dt;
                    if patch.timer <= 0.0 {
                        patch.phase = SpikePhase::Active;
                        patch.timer = SPIKE_ACTIVE_SECS;
                        patch.erupted = true;
                        erupted.push(i);
                    }
                }
                SpikePhase::Active => {
                    patch.timer -= dt;
                    if patch.timer <= 0.0 {
                        patch.phase = SpikePhase::Cooldown;
                        patch.timer = SPIKE_COOLDOWN_SECS;
                    }
                }
                SpikePhase::Cooldown => {
                    patch.timer -= dt;
                    if patch.timer <= 0.0 {
                        patch.phase = SpikePhase::Idle;
                        patch.timer = 0.0;
                    }
                }
                SpikePhase::Disabled => {}
            }
        }
        erupted
    }

    /// Moves a circle, sliding along anything it touches. Also removes the blocked part of
    /// `velocity`.
    pub fn slide(&self, mut pos: Vec2, velocity: &mut Vec2, dt: f32, radius: f32) -> Vec2 {
        let mut delta = *velocity * dt;
        for _ in 0..4 {
            let Some(hit) = self.sweep(pos, delta, radius) else {
                return pos + delta;
            };
            let next = Self::contact_point(pos, delta, hit);
            pos = self.hold_to_floor(pos, next, radius);
            delta *= 1.0 - hit.t;
            delta -= hit.normal * delta.dot(hit.normal).min(0.0);
            *velocity -= hit.normal * velocity.dot(hit.normal).min(0.0);
        }
        pos
    }

    /// Position just off a surface after touching it `hit.t` of the way along `delta`.
    pub fn contact_point(from: Vec2, delta: Vec2, hit: Hit) -> Vec2 {
        from + delta * hit.t + hit.normal * SKIN
    }

    /// `next`, unless that would take a circle off the open floor it is on at `from`.
    pub fn hold_to_floor(&self, from: Vec2, next: Vec2, radius: f32) -> Vec2 {
        if self.is_free(next, radius) || !self.is_free(from, radius) {
            next
        } else {
            from
        }
    }

    /// Whether a circle lies wholly in open floor.
    pub fn is_free(&self, pos: Vec2, radius: f32) -> bool {
        let slack = radius - SKIN * 2.0;
        let slack_sq = if slack > 0.0 { slack * slack } else { 0.0 };
        let wall_slack = slack + WALL_HALF_THICKNESS;
        let wall_slack_sq = if wall_slack > 0.0 {
            wall_slack * wall_slack
        } else {
            0.0
        };
        point_in_polygon(pos, &self.boundary)
            && self
                .edges()
                .all(|[a, b]| closest_on_segment(pos, a, b).distance_squared(pos) >= slack_sq)
            && self.walls.iter().filter(|w| w.alive).all(|w| {
                closest_on_segment(pos, w.seg[0], w.seg[1]).distance_squared(pos) >= wall_slack_sq
            })
            && self.pillars.iter().all(|&(c, r)| {
                let d = slack + r;
                d <= 0.0 || c.distance_squared(pos) >= d * d
            })
    }

    /// The nearest open spot to `pos`, searched outwards in rings. Used as a failsafe so a
    /// shell or body is never lost or trapped.
    pub fn recover(&self, pos: Vec2, radius: f32) -> Vec2 {
        let (min, max) = self.bounds();
        let start = if pos.is_finite() {
            pos.clamp(min, max)
        } else {
            self.center()
        };
        if self.is_free(start, radius) {
            return start;
        }
        const RING_STEP: f32 = 0.1;
        const SPOKES: u32 = 48;
        (1..800)
            .flat_map(|ring| {
                (0..SPOKES).map(move |spoke| {
                    let angle = spoke as f32 / SPOKES as f32 * std::f32::consts::TAU;
                    start + Vec2::from_angle(angle) * (ring as f32 * RING_STEP)
                })
            })
            .find(|&candidate| self.is_free(candidate, radius))
            .unwrap_or_else(|| self.center())
    }

    /// Whether nothing solid (ignoring `Grate` walls) lies between two points.
    pub fn line_clear(&self, from: Vec2, to: Vec2) -> bool {
        self.sweep_projectile(from, to - from, 0.0).is_none()
    }
}
