//! Procedural clearing generator: picks a room with a purpose, fills its plots with setpieces,
//! stands hazards where they set up a trick and foes at the posts that suit them.

use std::collections::BTreeSet;

use glam::Vec2;

use crate::arena::Arena;
use crate::bank;
use crate::collision::closest_on_segment;
use crate::content::{
    Plot, Post, Purpose, RegionDefinition, Role, ShapeDefinition, StampDefinition, Tag, Weighted,
};
use crate::game::Game;
use crate::layout::compose;
use crate::modes::{ChallengeSeal, RunRules};
use crate::progression;
use crate::registry::Catalog;
use crate::world::Tempo;

/// Minimum clearance between enemy spawns and the entrance archway (SPEC.md §9).
pub const ENTRANCE_CLEARANCE: f32 = 9.0;
/// Room left between squads that find no post to stand at.
const SQUAD_GAP: f32 = 1.6;
/// How many clearings between Sanctum Warden encounters.
pub const WARDEN_INTERVAL: u32 = 5;

/// What the run has already had, so the exits can offer something else and Wardens don't repeat.
#[derive(Debug, Clone, Default)]
pub struct Loadout {
    /// Every shell equipped at any point in this run.
    pub equipped: BTreeSet<String>,
    /// The shells in the clip now.
    pub held: BTreeSet<String>,
    /// The trinket currently held, if any (avoided on the next altar draw when alternatives exist).
    pub held_mod: Option<String>,
    /// Wardens already faced in the current rotation bag (cleared once all have appeared).
    pub seen_wardens: Vec<String>,
    /// Most recently fought Warden, avoided on the first draw after a bag reshuffle.
    pub last_warden: Option<String>,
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
    /// The shell or Frame Mod ID its pedestal offers.
    pub shell: String,
    /// True when this doorway offers a Frame Mod instead of a shell.
    pub is_mod: bool,
    pub risky: bool,
    pub next_region: usize,
    pub next_depth: u32,
}

/// A dedicated altar that rises in a cleared Warden chamber, offering one trinket.
#[derive(Debug, Clone)]
pub struct TrinketAltar {
    pub pos: Vec2,
    pub id: String,
}

/// A deterministic layout for one clearing.
#[derive(Debug, Clone)]
pub struct ClearingPlan {
    pub region: usize,
    pub depth: u32,
    pub shape_id: String,
    /// The room as built for this visit: plots filled and perhaps flipped.
    pub room: ShapeDefinition,
    pub is_warden: bool,
    /// The Warden ID placed in this clearing, if any.
    pub warden: Option<String>,
    pub risky: bool,
    pub spawns: Vec<(String, Vec2, Vec2)>,
    pub archways: Vec<Archway>,
    /// Optional trinket altar raised after the Warden falls.
    pub altar: Option<TrinketAltar>,
}

/// Tiny deterministic xorshift64 PRNG (zero external crate).
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        // SplitMix64 first: xorshift alone barely tells neighbouring seeds apart.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        // Zero is the one state xorshift never leaves.
        Self((z ^ (z >> 31)).max(1))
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

    /// An index under `count`, which must not be zero.
    pub(crate) fn below(&mut self, count: usize) -> usize {
        (self.next_u64() % count as u64) as usize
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

/// Draws a Warden from `pool` without repeating any seen in `loadout.seen_wardens`. When the
/// whole pool has been seen, restarts the bag while avoiding `loadout.last_warden`.
fn pick_warden<'a>(pool: &'a [Weighted], loadout: &Loadout, rng: &mut Rng) -> Option<&'a str> {
    let unseen: Vec<Weighted> = pool
        .iter()
        .filter(|w| !loadout.seen_wardens.iter().any(|s| s == &w.id))
        .filter(|w| {
            // On the first draw of a fresh bag, avoid repeating the last Warden fought.
            !loadout.seen_wardens.is_empty()
                || pool.len() <= 1
                || loadout.last_warden.as_deref() != Some(w.id.as_str())
        })
        .cloned()
        .collect();
    if !unseen.is_empty() {
        let chosen = rng.pick_weighted(&unseen)?;
        return pool.iter().find(|w| w.id == chosen).map(|w| w.id.as_str());
    }
    let fresh: Vec<Weighted> = pool
        .iter()
        .filter(|w| loadout.last_warden.as_deref() != Some(w.id.as_str()))
        .cloned()
        .collect();
    let fallback = if fresh.is_empty() {
        pool.to_vec()
    } else {
        fresh
    };
    let chosen = rng.pick_weighted(&fallback)?;
    pool.iter().find(|w| w.id == chosen).map(|w| w.id.as_str())
}

/// The rooms the run steps through in one region, in an order its seed decides. Stepping two
/// places a depth, with the Risk door one further on, means neither door leads back into the
/// kind of room just left.
fn chamber<'a>(
    catalog: &'a Catalog,
    region: &RegionDefinition,
    order: u64,
    depth: u32,
    risky: bool,
) -> &'a ShapeDefinition {
    let shapes = &catalog.content.shapes;
    let in_pool = |purpose: Option<Purpose>| {
        region
            .pools
            .shapes
            .iter()
            .filter_map(|w| Some((shapes.iter().find(|s| s.id == w.id)?, w.weight)))
            .filter(|(s, _)| purpose.is_none_or(|p| s.purpose == p))
            .collect::<Vec<_>>()
    };
    if depth == 0 {
        let gate = in_pool(Some(Purpose::Threshold))
            .first()
            .map(|&(s, _)| s)
            .or_else(|| shapes.iter().find(|s| s.purpose == Purpose::Threshold));
        if let Some(gate) = gate {
            return gate;
        }
    }
    let mut rooms = in_pool(Some(Purpose::Chamber));
    if rooms.is_empty() {
        rooms = in_pool(None);
    }
    // A weighted shuffle: a heavier room tends to come earlier.
    let mut rng = Rng::new(order);
    let mut keyed: Vec<(f32, &ShapeDefinition)> = rooms
        .into_iter()
        .map(|(room, weight)| (rng.f32().powf(weight.recip()), room))
        .collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    let step = depth as usize * 2 + usize::from(risky);
    keyed
        .get(step % keyed.len().max(1))
        .map_or(&shapes[0], |&(_, room)| room)
}

/// The hall a warden waits in: one made for it, else one made for any.
fn sanctum<'a>(catalog: &'a Catalog, warden: &str, rng: &mut Rng) -> Option<&'a ShapeDefinition> {
    let halls: Vec<&ShapeDefinition> = catalog
        .content
        .shapes
        .iter()
        .filter(|s| s.purpose == Purpose::Sanctum)
        .collect();
    let named: Vec<&ShapeDefinition> = halls
        .iter()
        .copied()
        .filter(|s| s.wardens.iter().any(|w| w == warden))
        .collect();
    let open: Vec<&ShapeDefinition> = halls
        .iter()
        .copied()
        .filter(|s| s.wardens.is_empty())
        .collect();
    let fits = [named, open, halls].into_iter().find(|l| !l.is_empty())?;
    Some(fits[rng.below(fits.len())])
}

/// Picks a stamp for a plot by the region's weights (1 if it names none), leaving out those
/// already standing in the room while others remain.
fn furnish<'a>(
    catalog: &'a Catalog,
    region: &RegionDefinition,
    plot: &Plot,
    used: &mut BTreeSet<&'a str>,
    rng: &mut Rng,
) -> Option<&'a StampDefinition> {
    let all: Vec<&StampDefinition> = plot
        .stamps
        .iter()
        .filter_map(|id| catalog.content.stamps.iter().find(|s| &s.id == id))
        .collect();
    let fresh: Vec<&StampDefinition> = all
        .iter()
        .copied()
        .filter(|s| !used.contains(s.id.as_str()))
        .collect();
    let choices = if fresh.is_empty() { all } else { fresh };
    let weighted: Vec<Weighted> = choices
        .iter()
        .map(|s| Weighted {
            id: s.id.clone(),
            weight: region
                .pools
                .stamps
                .iter()
                .find(|w| w.id == s.id)
                .map_or(1.0, |w| w.weight),
        })
        .collect();
    let id = rng.pick_weighted(&weighted)?;
    let stamp = choices.into_iter().find(|s| s.id == id)?;
    used.insert(&stamp.id);
    Some(stamp)
}

/// The clear radius a hazard needs: its body, and a lane round a drop.
fn room_needed(catalog: &Catalog, id: &str) -> Option<f32> {
    let (body, mind) = catalog.entity(id, Vec2::ZERO)?;
    Some(body.radius + body.half_length + mind.clearance())
}

/// Puts the room's own hazards down, then one from the region's pool at each spot.
fn place_hazards(
    catalog: &Catalog,
    region: &RegionDefinition,
    room: &ShapeDefinition,
    risky: bool,
    rng: &mut Rng,
    spawns: &mut Vec<(String, Vec2, Vec2)>,
) {
    let facing = |degrees: f32| Vec2::from_angle(degrees.to_radians()).rotate(Vec2::Y);
    for item in &room.hazards {
        spawns.push((
            item.hazard.clone(),
            item.at.into(),
            facing(item.rotation_deg),
        ));
    }
    let has = |id: &str, tag: Option<Tag>| {
        tag.is_none_or(|t| {
            catalog
                .entity_def(id)
                .is_some_and(|(d, _)| d.tags.contains(&t))
        })
    };
    for spot in room.spots.iter().filter(|s| risky || !s.risky) {
        let fits = |id: &str| {
            has(id, spot.tag) && room_needed(catalog, id).is_some_and(|r| r <= spot.room)
        };
        // Each time a kind turns up it grows less likely, so a room holds a mix.
        let thinned = |id: &str, weight: f32| {
            let seen = spawns.iter().filter(|(s, ..)| s == id).count();
            Weighted {
                id: id.to_string(),
                weight: weight / (1.0 + 2.0 * seen as f32),
            }
        };
        let mut pool: Vec<Weighted> = region
            .pools
            .hazards
            .iter()
            .filter(|w| fits(&w.id))
            .map(|w| thinned(&w.id, w.weight))
            .collect();
        // A spot that calls for a tag is filled even if the region has nothing carrying it.
        if pool.is_empty() && spot.tag.is_some() {
            pool = catalog
                .content
                .hazards
                .iter()
                .filter(|d| fits(&d.id))
                .map(|d| thinned(&d.id, 1.0))
                .collect();
        }
        if let Some(id) = rng.pick_weighted(&pool) {
            spawns.push((id.to_string(), spot.at.into(), facing(spot.rotation_deg)));
        }
    }
}

/// An open spot for a squad with no post to take: away from doors, hazards and other squads.
fn open_spot(
    arena: &Arena,
    room: &ShapeDefinition,
    taken: &[Vec2],
    radius: f32,
    rng: &mut Rng,
) -> Option<Vec2> {
    let (low, high) = arena.bounds();
    let entrance = Vec2::from(room.entrance);
    (0..48)
        .map(|_| Vec2::new(rng.range(low.x, high.x), rng.range(low.y, high.y)))
        .find(|&p| {
            p.distance(entrance) >= ENTRANCE_CLEARANCE + radius
                && arena.is_free(p, radius + 0.5)
                && room.exits.iter().all(|&e| p.distance(Vec2::from(e)) >= 3.6)
                && taken.iter().all(|&t| p.distance(t) >= radius + SQUAD_GAP)
        })
}

/// How poorly a spot introduces a bank shooter to a skater at `entrance`: nothing when cover
/// stands between them and there is a route round it.
fn unfair_perch(arena: &Arena, at: Vec2, radius: f32, entrance: Vec2) -> f32 {
    let exposed = if arena.line_clear(at, entrance) {
        1000.0
    } else {
        0.0
    };
    let route = bank::find(arena, &[], at, radius, entrance, None);
    let stuck = if !route.is_some_and(|r| r.in_view(entrance)) {
        500.0
    } else {
        0.0
    };
    exposed + stuck
}

/// Stands the warden at its place.
fn place_warden(
    catalog: &Catalog,
    room: &ShapeDefinition,
    warden: &str,
    spawns: &mut Vec<(String, Vec2, Vec2)>,
) {
    let count = catalog
        .entity_def(warden)
        .map_or(1, |(def, _)| def.cluster.max(1));
    let seat = room
        .posts
        .iter()
        .find(|p| p.role == Role::Warden)
        .map_or_else(
            || Arena::from_shape(room).center() + Vec2::new(0.0, -2.5),
            |p| p.at.into(),
        );
    for i in 0..count {
        let spread = (i as f32 - (count - 1) as f32 * 0.5) * 8.0;
        spawns.push((warden.to_string(), seat + Vec2::new(spread, 0.0), Vec2::Y));
    }
}

/// Enemy squads at the posts that suit them. Deeper clearings hold more of them, in bigger
/// herds, and unlock further kinds.
fn place_squads(
    catalog: &Catalog,
    region: &RegionDefinition,
    room: &ShapeDefinition,
    depth: u32,
    squads: u32,
    rng: &mut Rng,
    spawns: &mut Vec<(String, Vec2, Vec2)>,
) {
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
    let arena = Arena::from_shape(room);
    let mut free: Vec<Post> = room
        .posts
        .iter()
        .filter(|p| p.role != Role::Warden)
        .copied()
        .collect();
    let mut taken: Vec<Vec2> = Vec::new();
    let def = |id: &str| catalog.entity_def(id).map(|(d, _)| d);
    // A limited kind makes its first appearance on its own, among swarmers.
    let debut = pool
        .iter()
        .find(|w| def(&w.id).is_some_and(|d| d.per_room > 0 && d.min_depth == depth))
        .map(|w| w.id.as_str());
    let fodder = |w: &&Weighted| def(&w.id).is_some_and(|d| d.role == Role::Swarm);
    let mut placed: Vec<&str> = Vec::new();
    for squad in 0..squads {
        let open: Vec<Weighted> = pool
            .iter()
            .filter(|w| match debut {
                Some(id) if squad == 0 => w.id == id,
                Some(_) if pool.iter().any(|w| fodder(&w)) => fodder(w),
                _ => def(&w.id).is_none_or(|d| {
                    d.per_room == 0
                        || placed.iter().filter(|&&p| p == w.id).count() < d.per_room as usize
                }),
            })
            .cloned()
            .collect();
        let Some(enemy) = rng.pick_weighted(&open) else {
            break;
        };
        if let Some(w) = pool.iter().find(|w| w.id == enemy) {
            placed.push(&w.id);
        }
        let first_look = squad == 0 && debut.is_some();
        let (radius, cluster, role) = catalog
            .entity_def(enemy)
            .map_or((0.9, 1, Role::Any), |(d, _)| {
                (d.radius, progression::herd(d.cluster, depth), d.role)
            });
        // Its own kind of post first, then an open one, then any; spread out within those.
        let scores: Vec<f32> = free
            .iter()
            .map(|post| {
                let rank = if post.role == role {
                    0.0
                } else if post.role == Role::Any {
                    1.0
                } else {
                    2.0
                };
                let at = Vec2::from(post.at);
                let spread = taken.iter().map(|&t| t.distance(at)).fold(24.0, f32::min);
                // A newcomer that shoots is first seen behind cover, with a way round it.
                let shown = if first_look && role == Role::Ranged {
                    unfair_perch(&arena, at, radius, room.entrance.into())
                } else {
                    0.0
                };
                rank * 100.0 + shown - spread - rng.range(0.0, 10.0)
            })
            .collect();
        let best = (0..free.len()).min_by(|&a, &b| scores[a].total_cmp(&scores[b]));
        // No post shows it off: look for a spot that does.
        let hidden = best
            .filter(|&i| {
                first_look
                    && role == Role::Ranged
                    && unfair_perch(&arena, free[i].at.into(), radius, room.entrance.into()) > 0.0
            })
            .and_then(|_| {
                (0..40)
                    .filter_map(|_| open_spot(&arena, room, &taken, radius, rng))
                    .find(|&p| unfair_perch(&arena, p, radius, room.entrance.into()) == 0.0)
            });
        let at = match (hidden, best) {
            (Some(spot), _) => spot,
            (None, Some(i)) => Vec2::from(free.swap_remove(i).at),
            (None, None) => match open_spot(&arena, room, &taken, radius, rng) {
                Some(at) => at,
                None => continue,
            },
        };
        taken.push(at);
        for c in 0..cluster {
            let jitter = if cluster == 1 {
                Vec2::ZERO
            } else {
                let a = c as f32 / cluster as f32 * std::f32::consts::TAU;
                Vec2::from_angle(a) * (radius * 1.65)
            };
            spawns.push((enemy.to_string(), at + jitter, Vec2::Y));
        }
    }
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
    generate_in(catalog, seed, region_index, depth, risky, loadout, None)
}

/// As [`generate`], but in the room called `room_id` if there is one.
pub fn generate_in(
    catalog: &Catalog,
    seed: u64,
    region_index: usize,
    depth: u32,
    risky: bool,
    loadout: &Loadout,
    room_id: Option<&str>,
) -> ClearingPlan {
    generate_with_rules(
        catalog,
        seed,
        region_index,
        depth,
        risky,
        loadout,
        room_id,
        &RunRules::default(),
    )
}

/// Generates one deterministic clearing plan honoring the active [`RunRules`].
#[allow(clippy::too_many_arguments)]
pub fn generate_with_rules(
    catalog: &Catalog,
    seed: u64,
    region_index: usize,
    depth: u32,
    risky: bool,
    loadout: &Loadout,
    room_id: Option<&str>,
    rules: &RunRules,
) -> ClearingPlan {
    let risky = risky || rules.force_risk;
    let regions = &catalog.content.regions;
    let region_idx = region_index % regions.len();
    let region = &regions[region_idx];
    let region_salt = (region_idx as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    let mut rng = Rng::new(
        seed ^ (u64::from(depth).wrapping_mul(0xBF58_476D_1CE4_E5B9))
            ^ region_salt
            ^ if risky { 0x517C_C1B7_2722_0A95 } else { 0 },
    );

    let asked = room_id.and_then(|id| catalog.content.shapes.iter().find(|s| s.id == id));
    let warden = if rules.is_warden_depth(depth) {
        let drawn = pick_warden(&region.pools.wardens, loadout, &mut rng);
        // A hall asked for by name brings its own.
        asked
            .and_then(|room| room.wardens.first())
            .map(String::as_str)
            .or(drawn)
            .map(str::to_owned)
    } else {
        None
    };
    let order = seed ^ region_salt ^ 0x2545_F491_4F6C_DD1D;
    let chosen = asked
        .or_else(|| {
            warden
                .as_deref()
                .and_then(|w| sanctum(catalog, w, &mut rng))
        })
        .unwrap_or_else(|| chamber(catalog, region, order, depth, risky));
    let flip = chosen.mirror && rng.f32() < 0.5;
    let mut used = BTreeSet::new();
    let room = compose(chosen, flip, |plot| {
        furnish(catalog, region, plot, &mut used, &mut rng)
    });

    let mut spawns = Vec::new();
    if let Some(warden) = warden.as_deref() {
        place_warden(catalog, &room, warden, &mut spawns);
        place_hazards(catalog, region, &room, risky, &mut rng, &mut spawns);
    } else {
        place_hazards(catalog, region, &room, risky, &mut rng, &mut spawns);
        let squads = progression::squads(depth, risky)
            + u32::from(rules.seals.tier(ChallengeSeal::AllRisk).saturating_sub(1));
        place_squads(catalog, region, &room, depth, squads, &mut rng, &mut spawns);
    }

    // Bowling Alley seal: add extra heavy movable hazards via universal tags (no hardcoded IDs).
    if rules.extra_boulders {
        let heavy_pool: Vec<Weighted> = catalog
            .content
            .hazards
            .iter()
            .filter(|h| h.tags.contains(&Tag::Heavy) && h.tags.contains(&Tag::Movable))
            .map(|h| Weighted {
                id: h.id.clone(),
                weight: 1.0,
            })
            .collect();
        let arena = Arena::from_shape(&room);
        let mut taken: Vec<Vec2> = spawns.iter().map(|(_, p, _)| *p).collect();
        for _ in 0..2 * rules.seals.tier(ChallengeSeal::BowlingAlley).max(1) {
            if let Some(id) = rng.pick_weighted(&heavy_pool)
                && let Some(pos) = open_spot(&arena, &room, &taken, 1.35, &mut rng)
            {
                taken.push(pos);
                spawns.push((id.to_string(), pos, Vec2::Y));
            }
        }
    }

    if rules.seals.has(ChallengeSeal::ExtraChargers)
        && let Some((charger, _)) = catalog.entity_def("ember_charger")
    {
        let arena = Arena::from_shape(&room);
        let mut positions = Rng::new(rng.0 ^ 0xD4BA_F675_8A85_233B);
        let mut taken: Vec<Vec2> = spawns.iter().map(|(_, pos, _)| *pos).collect();
        for _ in 0..2 * rules.seals.tier(ChallengeSeal::ExtraChargers) {
            if let Some(pos) = open_spot(&arena, &room, &taken, charger.radius, &mut positions) {
                taken.push(pos);
                spawns.push((charger.id.clone(), pos, Vec2::Y));
            }
        }
    }

    // Build 2–3 exit archways; Finale chambers close with Victory instead of exit doors.
    let next_depth = depth + 1;
    let next_region = if warden.is_some() {
        (region_idx + 1) % regions.len()
    } else {
        region_idx
    };
    let archways = if rules.is_finale_depth(depth) || room.exits.is_empty() {
        Vec::new()
    } else {
        let single_door = || {
            vec![Archway {
                pos: single_exit_pos(&room),
                shell: String::new(),
                is_mod: false,
                risky: rules.force_risk,
                next_region,
                next_depth,
            }]
        };
        let doors = room.exits.len();
        let grows_clip = rules.clip_size(next_depth) > rules.clip_size(depth);
        let no_reward = rules.pure_kinetic || (rules.locked_loadout && !grows_clip);
        if no_reward {
            single_door()
        } else {
            let shells = rng.draw(&region.pools.shells, doors, |id| {
                if rules.unique_shells {
                    loadout.shell_rank(id)
                } else {
                    0
                }
            });
            room.exits
                .iter()
                .zip(shells)
                .enumerate()
                .map(|(i, (&exit, shell))| Archway {
                    pos: Vec2::from(exit),
                    shell,
                    is_mod: false,
                    risky: rules.force_risk || (i == doors - 1 && doors >= 2),
                    next_region,
                    next_depth,
                })
                .collect()
        }
    };

    // Cleared non-finale Warden chambers raise a dedicated Trinket Altar on the arena floor,
    // separate from the exit doors, offering one trinket to equip or swap like Isaac.
    let altar = if warden.is_some()
        && rules.allow_mods
        && !rules.is_finale_depth(depth)
        && !catalog.content.mods.is_empty()
    {
        let mod_pool: Vec<Weighted> = catalog
            .content
            .mods
            .iter()
            .map(|m| Weighted {
                id: m.id.clone(),
                weight: 1.0,
            })
            .collect();
        let picked = rng.draw(&mod_pool, 1, |id| {
            if loadout.held_mod.as_deref() == Some(id) {
                2
            } else {
                u8::from(loadout.equipped.contains(id))
            }
        });
        picked.into_iter().next().map(|id| {
            let arena = Arena::from_shape(&room);
            TrinketAltar {
                pos: altar_pos(&arena, &room),
                id,
            }
        })
    } else {
        None
    };

    ClearingPlan {
        region: region_idx,
        depth,
        shape_id: room.id.clone(),
        is_warden: warden.is_some(),
        warden,
        room,
        risky,
        spawns,
        archways,
        altar,
    }
}

/// Picks a clear spot near the middle of the arena for a Trinket Altar.
fn altar_pos(arena: &Arena, room: &ShapeDefinition) -> Vec2 {
    let entrance = Vec2::from(room.entrance);
    let clear = |p: Vec2| {
        arena.is_free(p, 1.8)
            && p.distance(entrance) >= 4.0
            && room.exits.iter().all(|&e| p.distance(Vec2::from(e)) >= 4.0)
    };
    if clear(Vec2::ZERO) {
        return Vec2::ZERO;
    }
    for radius in [2.2, 3.8, 5.4] {
        for i in 0..12 {
            let angle = (i as f32 / 12.0) * std::f32::consts::TAU;
            let p = Vec2::from_angle(angle) * radius;
            if clear(p) {
                return p;
            }
        }
    }
    // Fall back to the room's spawn center shifted slightly away from the entrance.
    Vec2::new(0.0, (entrance.y * -0.25).clamp(-3.0, 3.0))
}

/// Picks a single centered exit spot when a chamber offers no loadout reward.
fn single_exit_pos(room: &ShapeDefinition) -> Vec2 {
    let exits = &room.exits;
    if exits.len() % 2 == 1 {
        return Vec2::from(exits[exits.len() / 2]);
    }
    let avg = exits.iter().fold(Vec2::ZERO, |acc, &p| acc + Vec2::from(p)) / exits.len() as f32;
    let arena = Arena::from_shape(room);
    let clear = arena
        .pillars
        .iter()
        .all(|&(c, r)| c.distance(avg) > r + 2.2)
        && arena
            .walls
            .iter()
            .filter(|w| w.alive)
            .all(|w| closest_on_segment(avg, w.seg[0], w.seg[1]).distance(avg) > 2.2);
    if clear { avg } else { Vec2::from(exits[0]) }
}

/// Applies a generated plan onto a `Game` freshly made from `plan.room`.
pub fn populate(game: &mut Game, catalog: &Catalog, plan: &ClearingPlan) {
    game.world.tempo = Tempo(progression::tempo(plan.depth));
    let foe = |id: &str| {
        catalog
            .entity_def(id)
            .filter(|(_, foe)| *foe)
            .map(|(def, _)| def.radius)
    };
    let draw_in = game.tunables.up_close && !plan.is_warden;
    // Whatever stays put: foes drawn in must not land on it.
    let mut taken: Vec<Vec2> = plan
        .spawns
        .iter()
        .filter(|(id, ..)| draw_in && foe(id).is_none())
        .map(|(_, pos, _)| *pos)
        .collect();
    for (id, pos, facing) in &plan.spawns {
        let mut at = *pos;
        if draw_in && let Some(radius) = foe(id) {
            at = nearer(&game.arena, plan.room.entrance.into(), at, radius, &taken);
            taken.push(at);
        }
        game.spawn_entity(catalog, id, at, *facing);
    }
}

/// Foes this close to the way in stay where they are when the rest are drawn in.
const NEAR_ENOUGH: f32 = 11.0;
/// The share of the distance beyond that which foes drawn in keep, so they still come in turn.
const DISTANCE_KEPT: f32 = 0.4;

/// A free spot much nearer `entrance` than `pos` and in about the same direction, or `pos`.
fn nearer(arena: &Arena, entrance: Vec2, pos: Vec2, radius: f32, taken: &[Vec2]) -> Vec2 {
    let away = pos - entrance;
    let far = away.length();
    if far <= NEAR_ENOUGH {
        return pos;
    }
    let wanted = NEAR_ENOUGH + (far - NEAR_ENOUGH) * DISTANCE_KEPT;
    (0..8)
        .map(|ring| wanted + ring as f32 * 1.5)
        .take_while(|&out| out < far)
        .flat_map(|out| [0.0, 0.2, -0.2, 0.4, -0.4, 0.7, -0.7].map(|turn| (out, turn)))
        .map(|(out, turn)| entrance + Vec2::from_angle(turn).rotate(away / far) * out)
        .find(|&p| {
            arena.is_free(p, radius + 0.5)
                && taken.iter().all(|t| t.distance(p) >= radius * 2.0 + 0.6)
        })
        .unwrap_or(pos)
}
