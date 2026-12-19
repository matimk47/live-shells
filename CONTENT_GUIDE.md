# Content Guide — *Live Shells & Recall*

Everything under `assets/content/` is loaded and validated automatically on startup and in `cargo run -- --smoke-test`. Adding a new **Region**, **Shape**, **Stamp**, **Shell**, **Mod**, **Hazard**, **Enemy**, or **Warden** that reuses an existing `behavior_id` requires **zero Rust code changes**.

> **Rule:** Cross-interactions use universal **tags** and **verbs**, never pairwise entity ID checks. Every damageable enemy, crystal, or warden must include `breakable` in its `tags`.

---

## Directory Layout

```text
assets/content/
  regions/*.ron   # Palettes, shader environment, pentatonic scale, weighted pools
  shapes/*.ron    # Arena boundaries, pillars/walls, entrance, exits, shallow ponds
  stamps/*.ron    # Pre-validated hazard clusters placed by worldgen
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
        shapes: [(id: "wide_basin", weight: 1.0)],
        stamps: [(id: "prism_triangle", weight: 1.0)],
        hazards: [(id: "amber_crystal", weight: 1.0), (id: "prism_mirror", weight: 1.0)],
        enemies: [(id: "bell_drone", weight: 1.0)],
        wardens: [(id: "prism_weaver", weight: 1.0)],
        shells: [(id: "kinetic_standard", weight: 1.0)],
        mods: [(id: "wide_catch", weight: 1.0)],
    ),
)
```

*Door note:* A room's doors draw from `shells` (or `mods` after a Warden) without repeating. Shells never equipped in the run come first, then ones not in the clip; `weight` decides within each group.

*Music note:* Regions automatically alternate between the built-in ambient piano soundtracks (`SunkenCourtyard` on even indices, `AmberDusk` on odd indices) and retune procedural DSP cues to `scale`.

---

## 2. Shapes (`assets/content/shapes/*.ron`)

Playable floor outline `(x, z)` in metres, counter-clockwise when seen from above (`+x` right, `+z` toward the camera).

- Keep half-width around `14.0–18.0 m` and half-depth `<= 13.0 m` so the telephoto camera frames the entire clearing.
- Keep gaps between solid obstacles at least `3.2 m` and doorways at least `4.5 m`.
- At most **4** shallow `water` ponds per shape (shader uniform limit).

```ron
(
    id: "pillar_ring",
    boundary: [
        (-16.5, -5.5), (-16.5, 5.5), (-10.5, 11.5), (10.5, 11.5),
        (16.5, 5.5), (16.5, -5.5), (10.5, -11.5), (-10.5, -11.5),
    ],
    obstacles: [
        Pillar(center: (-6.5, -4.5), radius: 1.35),
        Wall(points: [(-3.0, 2.0), (3.0, 2.0)]),
    ],
    entrance: (0.0, 11.5),
    exits: [(-7.5, -11.5), (0.0, -11.5), (7.5, -11.5)],
    water: [
        (center: (0.0, 0.0), radius: 3.1),
    ],
)
```

---

## 3. Stamps (`assets/content/stamps/*.ron`)

Reusable geometric hazard clusters placed by `worldgen`. Every `hazard` ID must exist in `assets/content/hazards/`.

```ron
(
    id: "prism_triangle",
    footprint_radius: 3.6,
    items: [
        (hazard: "prism_mirror", offset: (-2.0, -1.0), rotation_deg: 35.0),
        (hazard: "prism_mirror", offset: (2.0, -1.0), rotation_deg: -35.0),
        (hazard: "amber_crystal", offset: (0.0, 1.5)),
    ],
)
```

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
    look: Crystal, // Sphere | Crystal | Boulder | Turret | Crab | Bell | Pebble | Mirror | Pit | Vent | Knot | Charger | Lancer
    color: Some("#FFB347"), // optional
    cluster: 2,    // optional, 1..=16; early clearings send only part of an enemy herd
    min_depth: 4,  // optional, enemies only: first clearing depth (0 = first room) it appears at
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

The validator checks all IDs, hex colors, weights, pool references, shape areas, pond counts, explosive/blast pairing, registered `behavior_id`s, and required/unknown/out-of-range params in one pass, and `--smoke-test` simulates every shape and pedestal headlessly. You can also test new content live inside the `F1` Sandbox room.
