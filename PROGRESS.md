# Progress

| Phase | Status |
|---|---|
| 0: Bootstrap and audit | Done (2026-12-18) |
| 1: Core graybox and physics tests | Done (2026-12-18); owner playtested: "works well" |
| 2: Content registry and core verbs | Done (2026-12-18); owner playtested: "fine" |
| 3: Art, shaders and juice | **In progress**; see "Phase 3 handoff" below |
| 4–6 | Not started |

## Phase 3 handoff

Branch `phase-3`. Keep it unmerged until Phase 3 is complete and the owner has playtested.

Done (checked in one windowed `--demo` screenshot, not playtested):
- Toon and floor shaders in `src/shading/` (WESL, embedded). Sand ripples, cracks, ponds with
  foam and caustics. `Tonemapping::None`, so palette colours reach the screen exactly.
- Palette easing on region change (`src/style.rs`), only unit-tested: there is one region.
- Bevelled rim blocks, walls, pillars, rubble, boulders, canyon floor, pond pebbles
  (`src/arena/mod.rs`, `src/mesh.rs`). Upright faces stay on the sim's collision lines.
- Inverted-hull outlines, soft contact shadows, two shadow cascades at 4096.
- Ponds are shape data (`water:` in the `.ron`, validated, at most 4). No effect on physics.

Still to do (spec sections 3 and 9):
- `src/vfx/` is still empty: shell ribbon trails, recall preview as ribbons (still gizmo lines
  in `src/shells/mod.rs`), particles (dust on hard turns, sparks, debris, muzzle, catch),
  spring scarf, drifting motes (`environment.motes`), swaying grass (`style.grass` is ready),
  pond ripple rings (feed `GroundUniform::rings` and `marks.w`), 30–50 ms hitstop on
  multi-kills and shatters (`Time<Virtual>::set_relative_speed`, counted down with
  `Time<Real>`) and micro screen shake.
  `mesh::Brush`, `Style::paint` and `Style::glow` are written for these; remove their
  `#[allow(dead_code)]` once used.
- Post: `Hdr` + `Bloom` with a threshold of 1.0, grain and vignette as a `FullscreenMaterial`
  scheduled after tonemapping.
- Pixel Mode toggle in the pause overlay: point the 3D camera's `RenderTarget` at a 640×360
  image with nearest sampling, show it through a `Camera2d` marked `IsDefaultUiCamera` on
  `RenderLayers::layer(1)`; `input::point` must then query `With<Camera3d>` and scale the cursor.
- The skater is still the Phase 1 cylinder and sphere. README is not updated.

Known flaws: pond shores and sand cracks show small square notches (try an integer hash or
gradient noise in `ground.wesl`). The sandbox has not been looked at with the new art.

Art references gathered earlier: chunky faceted rock stacks with light tops and cool shadows;
tapered trails with a bright core; round dust puffs that grow and break into rings.

## What works

- Hover-skate movement, dash, aim with gentle assist; gamepad and keyboard/mouse.
- A 3 or 4 shell orbiting clip: ricochets, settling, recall with preview rays, Perfect Catch.
- Swept collision against outlines (concave too), angled walls, pillars and bodies.
- Tags and verbs: every hazard and enemy is a body that reacts only to its tags, so any shell
  works on any of them.
- Six shells, four frame mods, six hazards and four enemies, all defined in `.ron` files and
  checked on startup. A new file that reuses a behaviour needs no code.
- A practice clearing with every hazard and enemy, which refills 3 s after the foes are gone.
- The F1 practice room: spawn anything, load any shell, fit any mod, watch each item's
  pedestal demonstration, switch region and adjust tuning.
- A placeholder pause overlay. Camera fits the clearing to any window shape.

Not there yet: audio (Phase 4), final art (Phase 3), health and shields, wardens and clearing
generation (Phase 5).

## Running

```sh
cargo run                               # borderless fullscreen
cargo run -- --windowed --sandbox       # start in the practice room
cargo run -- --smoke-test               # parse content and simulate play, no window
cargo run -- --demo --screenshot /tmp/frame.png   # scripted player, save a frame, exit
cargo run -- --exit-after 5             # close after N seconds
cargo test
FUZZ_RUNS=600 cargo test -p sim --test robustness   # ten times the usual random play
```

## Host audit

- Artix Linux (dinit), Hyprland on Wayland with XWayland. Wayland and X11 both verified,
  Vulkan on the RTX 4070 SUPER.
- rustc 1.100.1; Bevy 0.20.1 (needs 1.97.1 or newer). Verify APIs against
  `~/.cargo/registry/src/*/bevy*-0.20.1`; do not rely on memory of older Bevy.
- Also resolved: wgpu 30, winit 0.30, gilrs 0.11, rodio 0.22, glam 0.33, ron 0.12.
- Audio: PipeWire; the default output opened without warnings.
- Controller: Steam Controller (puck `28de:1304`). With it switched on and Steam running, the
  game sees `Steam Virtual Gamepad`. This kernel's `hid_steam` also lists the puck, for use
  with Steam closed (untried).

## Build storage (this machine)

The root disk was 98% full, so build output goes to a 25 GB ext4 image:

- Image: `/mnt/diskct/cargo-target/live-shells.img` (sparse, grows as used)
- Mounted at: `/mnt/diskct/cargo-target/live-shells` through a line in `/etc/fstab`
  (backup at `/etc/fstab.bak-live-shells`)
- Selected by `.cargo/config.toml` (git-ignored)
- The empty mount point is read-only, so builds fail if the image is not mounted.

Usage after Phase 1: about 5 GB. When full, run `cargo clean`. To grow it: unmount,
`truncate -s 40G`, `e2fsck -f`, `resize2fs` on the image, mount.

## Layout

- `crates/sim`: all gameplay logic, window-free. It must not depend on Bevy.
  - `world.rs`: bodies, shots, shards, blasts and the verbs.
  - `behaviors/`: what each `behavior_id` does. `registry.rs` is where they are listed.
  - `pedestal.rs`: the small stages that demonstrate shells and mods.
  - `practice.rs`: the practice clearing's layout and refill.
- `src/`: turns devices into `sim::game::Input`, steps the sim at 120 Hz and draws it.
  `entities/` draws bodies; `sandbox/` is the practice room.
- `assets/content/`: regions, shapes, stamps, shells, mods, hazards, enemies and wardens.

## Decisions that refine the spec

Agreed with the owner:

- Holding recall shows the preview rays; releasing recalls. A quick tap still feels immediate.
- 14–18 m is a clearing's half-width; half-depth stays at 13 m or less so it fits the locked
  camera. The default window is borderless fullscreen.
- Shapes for new things are modelled from image references.

Chosen during Phase 1, open to change:

- Recall passes over walls and pillars, so it can never trap a shell.
- Recall is not buffered, unlike fire and dash: a deferred recall would swallow a shot as soon
  as the 0.18 s lockout ended.
- Shells fire in fixed slot order.
- A flying shell deflects off a body that survives and passes through one that shatters.
- After its fourth bounce a shell brakes hard but can still strike until it drops below 5 m/s.
- Perfect Catch: a tap from 0.17 s before to 0.05 s after arrival, or a skate pass (at least
  85% of top speed, within about 16° of head-on). Taps during a recall that miss lock out
  further taps, and mashing keeps them locked.
- A dash follows the stick or the current drift. From a standstill, A only arms the catch.
- Only the most recently used gamepad drives the skater.
- The gamepad's View button also toggles the practice room. This is a development shortcut
  that the spec does not ask for.
- The camera eases out to 1.1× at most (the spec allows 1.2×).
- Wayland and X11 are both enabled (Bevy 0.20 default).
- Content is read from `assets/` beside the executable, else from the source tree. The
  executable lives on the build image, so the fallback matters when launching it directly.
- Phase 3 shaders should be embedded in the binary, for the same reason.

Chosen during Phase 2, open to change:

- Bouncing off a mirror costs a shell none of its bounces.
- A "bounce" for Prism, Arc and Superheated means a wall or mirror, not a body.
- Prism's three shards are the shell itself and two splinters, so no ammo is ever split away.
- Heavy Slug does 1 damage with a mass of 6, so a crab survives the first hit and is sent
  flying. It gets through the crab's armour.
- Superheated Bounce adds a whole point of damage, enough to matter against 2 health.
- Enemy shots are stopped by anything solid on the floor, and pass under airborne drones.
  Moving shells, shards and the tether beam break them.
- Walkers steer round chasms; anything knocked hard enough still goes over.
- A chasm is placed with a skater-wide lane between it and any wall.
- The Bell-Drone's "shield-charge" is 2 s of protection until shields exist in Phase 5.
- The practice clearing refills with nothing closer than 6 m to the skater.

## Open items

- Wardens are loaded and can be spawned, but stand still and cannot be damaged until Phase 5.
  Their `behavior_id` and params are not validated yet.
- Stamps are not checked against the spec's 3.2 m minimum gap. The Phase 5 generator needs it.
- Models are placeholders. Phase 3 owns the art.

## Playtest notes

The owner reported that Phase 1 works well and asked for no changes. These were not mentioned
individually, so revisit them if they come up:

- Rumble on firing and Perfect Catch.
- Skating feel, recall speed, aim assist strength (all adjustable in the practice room).
- Holding full stick towards a returning shell always gives a Perfect Catch through the skate
  pass rule. It may be too generous.
- If the sticks ever move the mouse instead, Steam is applying its desktop layout; add the game
  to Steam as a non-Steam game.

Phase 2 was called fine with no changes asked. Not mentioned individually: the Heavy Slug and
Superheated Bounce tuning, the curved recall preview, the shimmer halo and the practice refill.
