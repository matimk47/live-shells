//! Procedural clearing generator from validated shapes, stamps, hazards, enemies and wardens.

use std::collections::BTreeSet;

use glam::Vec2;

use crate::arena::Arena;
use crate::content::{ShapeDefinition, Tag, Weighted};
use crate::game::Game;
use crate::progression;
use crate::registry::Catalog;
use crate::world::Tempo;

/// Minimum clearance between enemy spawns and the entrance archway (SPEC.md §9).
pub const ENTRANCE_CLEARANCE: f32 = 9.0;
/// Minimum gap between placed obstacles / stamps (SPEC.md §9).
pub const MIN_GAP: f32 = 3.2;
/// How many clearings between Sanctum Warden encounters.
pub const WARDEN_INTERVAL: u32 = 5;

/// What an exit archway's pedestal offers when the clearing is complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchReward {
    Shell(String),
    Mod(String),
}

/// What the run has already had, so the exits can offer something else.
#[derive(Debug, Clone, Default)]
pub struct Loadout {
    /// Every shell equipped at any point in this run.
    pub equipped: BTreeSet<String>,
    /// The shells in the clip now.
    pub held: BTreeSet<String>,
    /// The frame mods fitted now.
    pub mods: BTreeSet<String>,
}

impl Loadout {
    /// Lower is offered first: never equipped, then not in the clip, then the rest.
    fn shell_rank(&self, id: &str) -> u8 {
        if self.held.contains(id) {
            2
        } else {
            u8::from(self.equipped.contains(id))
        }
    }
}

/// One exit archway leading to the next clearing.
#[derive(Debug, Clone)]
pub struct Archway {
    pub pos: Vec2,
    pub reward: ArchReward,
    pub risky: bool,
    pub next_region: usize,
    pub next_depth: u32,
}

/// A deterministic, fully-validated layout for one clearing.
#[derive(Debug, Clone)]
pub struct ClearingPlan {
    pub region: usize,
    pub depth: u32,
    pub shape_id: String,
    pub is_warden: bool,
    pub risky: bool,
    pub spawns: Vec<(String, Vec2, Vec2)>,
    pub archways: Vec<Archway>,
}

/// Tiny deterministic xorshift64 PRNG (zero external crate).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }

    fn pick_weighted<'a>(&mut self, pool: &'a [Weighted]) -> Option<&'a str> {
        let total: f32 = pool.iter().map(|w| w.weight).sum();
        if total <= 0.0 || pool.is_empty() {
            return None;
        }
        let mut roll = self.f32() * total;
        for item in pool {
            roll -= item.weight;
            if roll <= 0.0 {
                return Some(item.id.as_str());
            }
        }
        pool.last().map(|w| w.id.as_str())
    }

    /// Draws `count` ids from `pool`, lowest `rank` first and by weight within a rank. None
    /// comes up again until all of them have come up.
    fn draw(&mut self, pool: &[Weighted], count: usize, rank: impl Fn(&str) -> u8) -> Vec<String> {
        let mut drawn = Vec::with_capacity(count);
        let mut left = pool.to_vec();
        while drawn.len() < count {
            if left.is_empty() {
                left = pool.to_vec();
            }
            let best = left.iter().map(|w| rank(&w.id)).min();
            let tier: Vec<Weighted> = left
                .iter()
                .filter(|w| Some(rank(&w.id)) == best)
                .cloned()
                .collect();
            let Some(id) = self.pick_weighted(&tier) else {
                break;
            };
            left.retain(|w| w.id != id);
            drawn.push(id.to_string());
        }
        drawn
    }
}

pub fn is_warden_depth(depth: u32) -> bool {
    depth > 0 && depth.is_multiple_of(WARDEN_INTERVAL)
}

/// True when `pos` clears the arena boundary, pillars/walls, ponds, and previously placed spots.
fn open_spot(
    arena: &Arena,
    shape: &ShapeDefinition,
    pos: Vec2,
    radius: f32,
    placed: &[(Vec2, f32)],
    min_entrance: f32,
) -> bool {
    let entrance = Vec2::from(shape.entrance);
    if pos.distance(entrance) < min_entrance {
        return false;
    }
    if shape
        .exits
        .iter()
        .any(|&e| pos.distance(Vec2::from(e)) < 3.6)
    {
        return false;
    }
    if arena.recover(pos, radius + 0.5).distance(pos) > 0.35 {
        return false;
    }
    if shape
        .water
        .iter()
        .any(|w| pos.distance(Vec2::from(w.center)) < w.radius + radius * 0.4)
    {
        return false;
    }
    placed
        .iter()
        .all(|&(other, r)| pos.distance(other) >= r + radius + MIN_GAP * 0.5)
}

/// Generates one deterministic clearing plan from the catalog's region pools.
pub fn generate(
    catalog: &Catalog,
    seed: u64,
    region_index: usize,
    depth: u32,
    risky: bool,
    loadout: &Loadout,
) -> ClearingPlan {
    let regions = &catalog.content.regions;
    let region_idx = region_index % regions.len();
    let region = &regions[region_idx];
    let mut rng = Rng::new(
        seed ^ (u64::from(depth).wrapping_mul(0xBF58_476D_1CE4_E5B9))
            ^ ((region_idx as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
            ^ if risky { 0x517C_C1B7_2722_0A95 } else { 0 },
    );

    let warden = is_warden_depth(depth) && !region.pools.wardens.is_empty();
    let shape_id = if warden {
        // Prefer open symmetrical rooms for warden fights.
        catalog
            .content
            .shapes
            .iter()
            .find(|s| s.id == "pillar_ring" || s.id == "wide_basin")
            .map(|s| s.id.clone())
            .unwrap_or_else(|| region.pools.shapes[0].id.clone())
    } else {
        rng.pick_weighted(&region.pools.shapes)
            .unwrap_or(&region.pools.shapes[0].id)
            .to_string()
    };
    let shape = catalog
        .content
        .shapes
        .iter()
        .find(|s| s.id == shape_id)
        .unwrap_or(&catalog.content.shapes[0]);
    let arena = Arena::from_shape(shape);
    let center = arena.center();

    let mut placed: Vec<(Vec2, f32)> = Vec::new();
    let mut spawns: Vec<(String, Vec2, Vec2)> = Vec::new();

    if warden {
        // Place the region's Sanctum Warden in the northern courtyard with flanking props.
        if let Some(warden_id) = rng.pick_weighted(&region.pools.wardens) {
            let count = catalog
                .entity_def(warden_id)
                .map_or(1, |(def, _)| def.cluster.max(1));
            for i in 0..count {
                let spread = if count == 1 {
                    0.0
                } else {
                    (i as f32 - (count - 1) as f32 * 0.5) * 8.0
                };
                let pos = center + Vec2::new(spread, -2.5);
                spawns.push((warden_id.to_string(), pos, Vec2::Y));
                placed.push((pos, 2.4));
            }
        }
        // Helpful reflector/explosive hazards chosen by tag so custom content works cleanly.
        let reflector_id = region
            .pools
            .hazards
            .iter()
            .map(|w| w.id.as_str())
            .find(|id| {
                catalog
                    .entity_def(id)
                    .is_some_and(|(d, _)| d.tags.contains(&Tag::Reflector))
            })
            .or_else(|| {
                catalog
                    .content
                    .hazards
                    .iter()
                    .find(|d| d.tags.contains(&Tag::Reflector))
                    .map(|d| d.id.as_str())
            });
        let explosive_id = region
            .pools
            .hazards
            .iter()
            .map(|w| w.id.as_str())
            .find(|id| {
                catalog
                    .entity_def(id)
                    .is_some_and(|(d, _)| d.tags.contains(&Tag::Explosive))
            })
            .or_else(|| {
                catalog
                    .content
                    .hazards
                    .iter()
                    .find(|d| d.tags.contains(&Tag::Explosive))
                    .map(|d| d.id.as_str())
            });
        for side in [-1.0_f32, 1.0] {
            if let Some(id) = reflector_id {
                let mpos = center + Vec2::new(side * 10.5, 1.5);
                if open_spot(&arena, shape, mpos, 1.2, &placed, 5.5) {
                    spawns.push((id.into(), mpos, Vec2::new(-side, 0.7).normalize()));
                    placed.push((mpos, 1.4));
                }
            }
            if let Some(id) = explosive_id {
                let cpos = center + Vec2::new(side * 9.0, -5.5);
                if open_spot(&arena, shape, cpos, 0.9, &placed, 6.0) {
                    spawns.push((id.into(), cpos, Vec2::Y));
                    placed.push((cpos, 1.1));
                }
            }
        }
    } else {
        // 1) Place 2 disciplined centerpiece stamps (3 on Risk clearings) across the grand hall.
        let stamp_count = if risky { 3 } else { 2 };
        for i in 0..stamp_count {
            let Some(stamp_id) = rng.pick_weighted(&region.pools.stamps) else {
                break;
            };
            let Some(stamp) = catalog.content.stamps.iter().find(|s| s.id == stamp_id) else {
                continue;
            };
            for _attempt in 0..28 {
                let side = if i == 0 {
                    rng.range(-24.0, -7.0)
                } else if i == 1 {
                    rng.range(7.0, 24.0)
                } else {
                    rng.range(-12.0, 12.0)
                };
                let cand = center + Vec2::new(side, rng.range(-14.0, 7.0));
                if open_spot(
                    &arena,
                    shape,
                    cand,
                    stamp.footprint_radius + 0.8,
                    &placed,
                    8.5,
                ) {
                    placed.push((cand, stamp.footprint_radius + 1.0));
                    for item in &stamp.items {
                        let offset = Vec2::from(item.offset);
                        let facing =
                            Vec2::from_angle(item.rotation_deg.to_radians()).rotate(Vec2::Y);
                        spawns.push((item.hazard.clone(), cand + offset, facing));
                    }
                    break;
                }
            }
        }

        // 2) Add 2–3 clean outer-lane hazards spread across the larger wings.
        let extra_hazards = 2 + usize::from(risky);
        for i in 0..extra_hazards {
            let Some(hazard_id) = rng.pick_weighted(&region.pools.hazards) else {
                break;
            };
            let rad = catalog
                .entity_def(hazard_id)
                .map_or(1.0, |(d, _)| d.radius + d.body.length * 0.5);
            let lane_sign = if i % 2 == 0 { -1.0_f32 } else { 1.0 };
            for _attempt in 0..24 {
                let cand =
                    center + Vec2::new(lane_sign * rng.range(10.0, 29.0), rng.range(-17.0, 10.0));
                if open_spot(&arena, shape, cand, rad + 0.8, &placed, 7.5) {
                    placed.push((cand, rad + 1.1));
                    let angle = rng.range(0.0, std::f32::consts::TAU);
                    spawns.push((hazard_id.to_string(), cand, Vec2::from_angle(angle)));
                    break;
                }
            }
        }

        // 3) Enemy squads spread across the labyrinth. Deeper clearings hold more of them, in
        // bigger herds, and unlock further kinds.
        let unlocked: Vec<Weighted> = region
            .pools
            .enemies
            .iter()
            .filter(|w| {
                catalog
                    .entity_def(&w.id)
                    .is_some_and(|(d, _)| d.min_depth <= depth)
            })
            .cloned()
            .collect();
        // A region made only of late enemies still has to hold something.
        let pool = if unlocked.is_empty() {
            &region.pools.enemies
        } else {
            &unlocked
        };
        for _ in 0..progression::squads(depth, risky) {
            let Some(enemy_id) = rng.pick_weighted(pool) else {
                break;
            };
            let (rad, cluster) = catalog.entity_def(enemy_id).map_or((0.9, 1), |(d, _)| {
                (d.radius, progression::herd(d.cluster, depth))
            });
            for _attempt in 0..28 {
                let cand = center + Vec2::new(rng.range(-32.0, 32.0), rng.range(-20.0, 12.0));
                if open_spot(&arena, shape, cand, rad + 1.0, &placed, ENTRANCE_CLEARANCE) {
                    placed.push((cand, rad + 1.4));
                    for c in 0..cluster {
                        let jitter = if cluster == 1 {
                            Vec2::ZERO
                        } else {
                            let a = c as f32 / cluster as f32 * std::f32::consts::TAU;
                            Vec2::from_angle(a) * (rad * 1.65)
                        };
                        spawns.push((enemy_id.to_string(), cand + jitter, Vec2::Y));
                    }
                    break;
                }
            }
        }
    }

    // Build 2–3 exit archways: at least one Chill and one Risk fork!
    let next_depth = depth + 1;
    let next_region = if warden {
        (region_idx + 1) % regions.len()
    } else {
        region_idx
    };
    let doors = shape.exits.len();
    let rewards: Vec<ArchReward> = if warden && !region.pools.mods.is_empty() {
        rng.draw(&region.pools.mods, doors, |id| {
            u8::from(loadout.mods.contains(id))
        })
        .into_iter()
        .map(ArchReward::Mod)
        .collect()
    } else {
        rng.draw(&region.pools.shells, doors, |id| loadout.shell_rank(id))
            .into_iter()
            .map(ArchReward::Shell)
            .collect()
    };
    let archways = shape
        .exits
        .iter()
        .zip(rewards)
        .enumerate()
        .map(|(i, (&exit, reward))| Archway {
            pos: Vec2::from(exit),
            reward,
            risky: i == doors - 1 && doors >= 2,
            next_region,
            next_depth,
        })
        .collect();

    ClearingPlan {
        region: region_idx,
        depth,
        shape_id,
        is_warden: warden,
        risky,
        spawns,
        archways,
    }
}

/// Applies a generated plan onto a freshly created `Game`.
pub fn populate(game: &mut Game, catalog: &Catalog, plan: &ClearingPlan) {
    game.world.tempo = Tempo(progression::tempo(plan.depth));
    for (id, pos, facing) in &plan.spawns {
        game.spawn_entity(catalog, id, *pos, *facing);
    }
}
