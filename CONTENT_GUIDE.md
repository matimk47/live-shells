# Content Guide — *Live Shells & Recall*

Everything under `assets/content/` is loaded and validated automatically on startup and in `cargo run -- --smoke-test`. Adding a new **Region**, **Room**, **Setpiece**, **Shell**, **Mod**, **Hazard**, **Enemy**, or **Warden** that reuses an existing `behavior_id` requires **zero Rust code changes**.

> **Rule:** Cross-interactions use universal **tags** and **verbs**, never pairwise entity ID checks. Every damageable enemy, crystal, or warden must include `breakable` in its `tags`.

---

## Directory Layout

```text
assets/content/
  regions/*.ron   # Palettes, shader environment, pentatonic scale, weighted pools
  shapes/*.ron    # Rooms: outline, cover, where foes stand, clutter, floor designs
  stamps/*.ron    # Setpieces that fill a room's plots
  shells/*.ron    # Launchable clip shells
  mods/*.ron      # Sanctum Frame/Barrel sidegrades
  hazards/*.ron   # Environmental props and traps
  enemies/*.ron   # Standard foes
  wardens/*.ron   # Sanctum minibosses (every 5 clearings)
```

Every `.ron` file defines exactly one entry. Files are loaded in sorted filename order. IDs must be unique within each category, and `hazards/`, `enemies/`, and `wardens/` share a single spawnable ID namespace. All structs use `#[serde(deny_unknown_fields)]`, so typos are caught on boot.

---

## Universal Tags

Use lowercase snake_case inside `tags: [...]`:

| Tag | Effect |
|---|---|
| `bouncy` | Reflects off walls, pillars, and mirrors |
| `conductive` | Carries electrical arcs from shocks/tethers to nearby conductive bodies |
| `breakable` | Can take damage from shells, blasts, shocks, and crushes |
| `explosive` | Triggers `body.blast` radial shockwave/damage on destruction (requires `body.blast: Some(...)`) |
| `movable` | Responds to forces (`apply_force`) and pulls (`pull_toward`) |
| `heavy` | Crushes bodies hit above `3.0 m/s`; pierces directional armor plates |
| `magnetic` | Responds to vortex/magnetic pulls |
| `reflector` | Mirrors and cleanly reflects incoming shells without spending a bounce |

---

## 1. Regions (`assets/content/regions/*.ron`)

All colors must be `#RRGGBB`. `player`, `shell`, `recall`, `telegraph`, `foliage`, `foliage_tip`, `sky`, `horizon`, and `glow` are optional and have built-in defaults. `scale.semitones` must contain **exactly 5 rising semitones** for a pentatonic scale.

```ron
(
    id: "alabaster_citadel",
    name: "Alabaster Citadel",
    palette: (
        ground: "#EDEAE2",
        wall: "#8E8478",
        wall_top: "#C7BEB2",
        shadow: "#3B4254",
        accent: "#5BC0BE",
        water: Some("#6CA6C1"), // or None
        foliage: "#6F8A52",     // plants and the growth between flagstones
        foliage_tip: "#E8D98A", // lit leaf tips and blossoms
        sky: "#151A30",         // the drop around the arena
        horizon: "#7A86B0",     // the haze it fades into
        glow: "#FFC46B",        // lanterns, runes and fissures
    ),
    environment: (
        ripple: 0.45,
        cracks: 0.25,
        friction: 1.0,
        fog: 0.14,
        sun_azimuth_deg: 115.0,
        sun_elevation_deg: 42.0,
        motes: 0.6,
    ),
    // F major pentatonic.
    scale: (root_hz: 349.23, semitones: [0, 2, 4, 7, 9]),
    pools: (
        shapes: [(id: "gatehouse", weight: 1.0), (id: "bazaar", weight: 1.0)],
        stamps: [(id: "prism_triangle", weight: 2.0)],
        hazards: [(id: "amber_crystal", weight: 1.0), (id: "prism_mirror", weight: 1.0)],
        enemies: [(id: "bell_drone", weight: 1.0)],
        wardens: [(id: "prism_weaver", weight: 1.0)],
        shells: [(id: "kinetic_standard", weight: 1.0)],
    ),
)
```

*Room note:* `pools.shapes` lists the rooms this region uses. A run opens on its first `Threshold` room and then shuffles its `Chamber` rooms (heavier ones tend to come sooner), so give it several (the tests ask the shipped regions for four). `pools.stamps` only sets how often a setpiece is chosen where a plot offers it; unlisted ones weigh 1.

*Door note:* A room's doors draw from `shells` without repeating. Shells never equipped in the run come first, then ones not in the clip; `weight` decides within each group.

*Music note:* Regions automatically alternate between the built-in ambient piano soundtracks (`SunkenCourtyard` on even indices, `AmberDusk` on odd indices) and retune procedural DSP cues to `scale`.

---

## 2. Rooms (`assets/content/shapes/*.ron`)

A room is a place that had a job. Positions are `(x, y)` in metres on the floor, `+x` right and `+y` toward the camera, so the entrance is usually at the largest `y` and the exits at the smallest.

```ron
(
    id: "bazaar",
    name: "The Bazaar",            // shown on the entry banner
    purpose: Chamber,              // Chamber (default) | Threshold | Sanctum | Practice
    wardens: [],                   // Sanctum only: the wardens this hall was made for
    mirror: true,                  // default true: half of all visits are mirrored
    boundary: [(-34.0, -21.0), (34.0, -21.0), (34.0, 21.0), (-34.0, 21.0)],
    obstacles: [
        Pillar(center: (0.0, -5.0), radius: 1.6, look: Well),
        Wall(points: [(-13.0, 12.0), (-7.0, 12.0)], look: Tomb),
        Wall(points: [(3.0, 8.0), (9.0, 8.0)], kind: Grate),
    ],
    entrance: (0.0, 21.0),
    exits: [(-14.0, -21.0), (14.0, -21.0)],
    water: [(center: (15.0, 0.0), radius: 3.0)],
    patches: [(kind: Ice, center: (-15.0, 0.0), half: (3.0, 3.0))],
    hazards: [(hazard: "chasm", at: (0.0, 8.0))],          // always here
    spots: [(at: (-6.0, -1.0), room: 1.2, tag: Some(explosive), risky: false)],
    posts: [(at: (-8.0, -16.0), role: Ranged)],
    decor: [(kind: Stall, at: (-8.0, 10.0), turn_deg: 90.0)],
    inlays: [
        Strip(center: (0.0, 0.0), half: (5.0, 19.0), tone: Paving),
        Ring(center: (0.0, -5.0), radius: 3.4, width: 0.7, tone: Dark),
    ],
    plots: [(at: (-20.0, 8.0), half: (4.5, 3.5), flip: false, stamps: ["market_stall", "pottery_yard"])],
)
```

| Field | What it does |
|---|---|
| `spots` | A place for a hazard from the region's pool. Only one with radius (plus clearance) up to `room` goes there; `tag` narrows it further; `risky` spots fill only behind a Risk door. |
| `posts` | Where a squad stands. Each squad takes a post matching its `role`, spread out from the others; `Warden` marks the Sanctum Warden's place. |
| `decor` | Breakable clutter. It blocks nothing. |
| `inlays` | Floor designs. `tone` is `Paving`, `Dark` or `Brass`. |
| `plots` | A space filled by one of the listed setpieces, preferring ones not already in the room. `flip` mirrors it, so write stamps for the left side and flip them on the right. |

`Role` is `Any`, `Ranged`, `Guard`, `Flyer`, `Swarm`, `Rusher` or `Warden`.

**Looks** change nothing but the drawing. Pillars: `Column` (default), `Statue`, `Tree`, `Furnace`, `Stack`, `Well`, `Rock`. Stone walls: `Masonry` (default), `Hedge`, `Tomb`, `Counter`.

**Clutter** (`DecorKind`), with the radius that breaks it: `Candles` 0.32, `Pot` 0.4, `Amphora` and `Sack` 0.45, `Brazier` and `Bones` 0.5, `Barrel` 0.55, `Crate`, `Planter` and `Statue` 0.6, `Rack` and `Bench` 0.8, `Stall` 1.2. Its long side lies along `x` and its front faces `+y` at `turn_deg: 0`. Shells, enemy shots, lasers, blasts, the skater at 4 m/s and loose bodies at 6 m/s smash it.

**Rules the tests enforce** (`cargo test -p sim --test rooms`, over every plot option and both mirrorings):

- At least `3.2 m` between solid obstacles; doorways clear.
- At most 4 ponds, 16 pillars, and 64 outline edges plus walls (shader limits).
- Posts on open floor, at least 10.5 m from the entrance, and reachable on foot; every exit reachable.
- Chambers need at least 8 posts.
- Clutter overlaps nothing: no walls, doorways, posts, hazards, spots or other clutter.
- Every region has at least 4 chambers, and every warden a hall.

---

## 3. Setpieces (`assets/content/stamps/*.ron`)

A small arrangement that drops into a plot. Positions are relative to its middle, and everything must stay inside `half`, which must fit the plot.

```ron
(
    id: "prism_triangle",
    half: (3.6, 3.0),
    hazards: [
        (hazard: "prism_mirror", at: (-2.0, -1.0), rotation_deg: 35.0),
        (hazard: "prism_mirror", at: (2.0, -1.0), rotation_deg: -35.0),
        (hazard: "amber_crystal", at: (0.0, 1.5)),
    ],
)
```

It may also carry `obstacles`, `water`, `patches`, `spots`, `posts` and `decor`, written as in a room.

---

## 4. Shells (`assets/content/shells/*.ron`)

```ron
(
    id: "kinetic_standard",
    name: "Kinetic",
    behavior_id: "kinetic_standard",
    tags: [bouncy],
    speed_scale: 1.0,
    damage: 1.0,
    mass: 1.0,
    max_bounces: 4,
    color: Some("#2EE6D6"), // optional
    params: {},
)
```

Registered shell `behavior_id`s and exact params:

| `behavior_id` | Params |
|---|---|
| `kinetic_standard` | *(none)* |
| `heavy_slug` | *(none)* |
| `tether` | `beam_damage` (> 0), `shock_power` (> 0) |
| `prism` | `spread_deg` (1..=90), `shard_speed` (> 0), `shard_secs` (> 0) |
| `vortex` | `pull_radius` (> 0), `pull_accel` (> 0) |
| `arc` | `turn_per_speed` (> 0) |
| `curved_recall` | `curve` (> 0) |

---

## 5. Mods (`assets/content/mods/*.ron`)

No door offers a mod; fit one in the practice room (F1).

```ron
(
    id: "wide_catch",
    name: "Wide Catch",
    behavior_id: "wide_catch",
    color: Some("#FFD166"),
    params: {"window_scale": 1.6, "pulse_secs": 0.8},
)
```

Registered mod `behavior_id`s and exact params:

| `behavior_id` | Params |
|---|---|
| `superheated_bounce` | `speed_boost` (> 0), `damage_bonus` (> 0) |
| `wide_catch` | `window_scale` (1..=3), `pulse_secs` (> 0) |
| `catch_shockwave` | `radius` (> 0), `force` (> 0) |

---

## 6. Hazards, Enemies & Wardens

All three share the `EntityDefinition` schema. The folder determines whether an entity is a hazard (`foe = false`) or a foe (`foe = true`).

```ron
(
    id: "amber_crystal",
    name: "Resonant Amber Crystal",
    behavior_id: "inert",
    tags: [breakable, explosive, conductive],
    radius: 0.7,
    health: 1.0, // optional, default 1.0
    body: (
        mass: 1.0,     // optional, default 1.0
        drag: 0.0,     // optional
        airborne: false,
        contact: false,
        floor: false,
        length: 0.0,   // non-zero creates a straight panel instead of a circle
        blast: Some((radius: 3.5, force: 14.0, damage: 2.0)), // required iff `explosive` tag set
    ),
    role: Any,     // optional, enemies only: the kind of post it takes
    look: Crystal, // Sphere | Crystal | Boulder | Turret | Crab | Bell | Pebble | Mirror | Pit | Vent | Knot | Charger | Lancer | Bastion | Pendulum | Weaver | Heron | Beetle
    color: Some("#FFB347"), // optional
    cluster: 2,    // optional, 1..=16; early clearings send only part of an enemy herd
    min_depth: 4,  // optional, enemies only: first clearing depth (0 = first room) it appears at
    per_room: 1,   // optional, enemies only: most squads of it in one clearing (0 = no limit);
                   // a limited kind first appears on its own at `min_depth`, among `Swarm` enemies
    volley: Some((every_secs: 3.0, count: 3, spread_deg: 16.0)), // optional, enemies only: bullets
                   // it also fires in the Roll & Reload style
    params: {},
)
```

Registered entity `behavior_id`s and exact params:

| Category | `behavior_id` | Params |
|---|---|---|
| Hazard | `inert` | *(none)* |
| Hazard | `chasm` | `cushion` (> 0) |
| Hazard | `vent` | `period_secs` (> 0), `puff_secs` (0.05..=period-0.1), `shell_boost` (> 0), `stun_secs` (> 0) |
| Hazard | `rope_trap` | `reach` (> 0), `slab_radius` (> 0), `fall_secs` (> 0), `damage` (> 0) |
| Enemy | `sentinel_turret` | `telegraph_secs` (0.85..=1.20), `shot_speed` (8.5..=13.0), `cooldown_secs` (> 0) |
| Enemy | `shield_crab` | `speed` (> 0), `turn_deg_per_sec` (> 0), `armor_half_deg` (0..=180) |
| Enemy | `bell_drone` | `drift` (> 0) |
| Enemy | `pebble_bot` | `speed` (> 0) |
| Enemy | `charger_bomb` | `walk_speed` (> 0), `charge_speed` (> 0), `charge_range` (> 0), `windup_secs` (0.25..=1.5), `rush_secs` (0.3..=2.0), `turn_deg_per_sec` (20..=240) |
| Enemy | `laser_prism` | `telegraph_secs` (0.85..=1.20), `fire_secs` (0.4..=2.5), `cooldown_secs` (> 0), `sweep_deg_per_sec` (0..=90), `bounces` (0..=4) |
| Enemy | `bankshot_heron` | `telegraph_secs` (0.85..=1.20), `shot_speed` (8.5..=13.0), `cooldown_secs` (> 0), `walk_speed` (> 0) |
| Enemy | `kiln_beetle` | `speed` (> 0), `tip_secs` (> 0), `fuse_secs` (> 0), `blast_radius` (> 0), `blast_damage` (> 0), `cooldown_secs` (> 0; keep above `fuse_secs`) |
| Warden | `bastion_crab` | `plates` (2..=6), `plate_turn_deg_per_sec` (5..=120) |
| Warden | `twin_pendulum` | `revive_secs` (2.5..=10.0), `orbit_speed` (0.2..=2.5) |
| Warden | `prism_weaver` | `telegraph_secs` (0.85..=1.20), `shot_speed` (8.5..=13.0), `cooldown_secs` (> 0) |

> **Warden Room Note:** `worldgen` automatically places flanking reflector (`Tag::Reflector`) and explosive (`Tag::Explosive`) hazards chosen from the region's hazard pool (or any loaded hazard with those tags), keeping custom content sets free of hardcoded IDs.

---

## Adding a Brand-New `behavior_id` (Code Path)

If you need completely new mechanics rather than tuning parameters:

1. Implement `Behavior` (entity) or `Hooks` (shell/mod) under `crates/sim/src/behaviors/`, reading every param through `Reader` (`need`, `within`, `positive`). A shell or mod's `demo_behavior` is what its exit door shows, so script it to make the effect visible in one short loop.
2. Register it in `Registry::default()` inside `crates/sim/src/registry.rs`.
3. Add a `.ron` file under `assets/content/` referencing the new `behavior_id`.
4. Add unit/integration tests under `crates/sim/tests/`.

---

## Verifying New Content

Run:

```sh
cargo test -p sim --test content
cargo run -- --smoke-test
```

To check a layout without opening the game, draw every room from above as SVG (depth and seed are optional):

```sh
cargo run -p sim --example roommap -- /tmp/maps 8 1
```

To see one in the game: `cargo run -- --demo --room bazaar --depth 1 --overview --screenshot /tmp/bazaar.png`.

The validator checks all IDs, hex colors, weights, pool references, shape areas, pond counts, that setpieces fit their plots, explosive/blast pairing, registered `behavior_id`s, and required/unknown/out-of-range params in one pass, and `--smoke-test` simulates every shape and pedestal headlessly. You can also test new content live inside the `F1` Sandbox room.
