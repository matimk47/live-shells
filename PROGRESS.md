# Progress

| Phase | Status |
|---|---|
| 0: Bootstrap and audit | Done (2026-12-18) |
| 1: Core graybox and physics tests | Done (2026-12-18); owner playtested: "works well" |
| 2: Content registry and core verbs | Done (2026-12-18); owner playtested: "fine" |
| 3: Art, shaders and juice | Done (2026-12-18); owner approved ("Its fine so lets continue") |
| 4: Procedural audio | Done (2026-12-18); owner approved ("These are good") |
| 5: Seamless world stitching, wardens and persistence | Done (2026-12-19); owner approved ("Continue to the next phase") |
| 6: Pause menu, polish and verification | In progress |

## Phase 5 handoff

Branch `phase-5` (branched from `phase-4` commit `8410cf1`).

Done:
- **Content (`assets/content/`):**
  - 3 regions: `01_sunlit_sandstone_canyon.ron`, `02_sunken_jade_oasis.ron`, `03_twilight_basalt_salt_flats.ron` (palettes, environments, scales and weighted pools matching `SPEC.md`).
  - 4 playable shapes (`wide_basin`, `pillar_ring`, `canyon_bend`, `twin_islands`) — all pass obstacle gap, doorway and adversarial dummy-clearance checks.
  - 4 stamps (`crystal_and_boulder`, `prism_triangle`, `crystal_cluster`, `trap_alley`).
  - 3 Sanctum Wardens (`bastion_crab`, `twin_pendulums`, `prism_weaver`) — all tagged `breakable`, validated and registered.
- **Sim (`crates/sim/`):**
  - `src/behaviors/wardens.rs`: `BastionCrab` (rotating armor plates blocking light hits, vulnerable in gaps or to `Heavy`/blasts), `TwinPendulum` (linked jade bells with 4.5 s anti-stalemate revive; room clears when both are downed together in `world.rs`), and `PrismWeaver` (gliding diamond firing telegraphed 3-bolt fans).
  - `src/worldgen.rs`: deterministic seeded clearing generator honoring ≥ 9.0 m entrance clearance, ≥ 3.2 m obstacle/stamp gaps, weighted pools, Risk vs. Chill exit archways, and Sanctum Warden encounters every 5 clearings (offering Frame Mods and transitioning to the next region).
  - Diegetic shield petals on `Player` (`petals: 3`): lose 1 on hit (`PetalLost` / `RunLost` at 0), regrow 1 on no-hit room clear or 3+ enemy single-recall skewer (`PetalRegrown`).
  - Integration tests in `crates/sim/tests/phase5.rs` (plus updated `verbs.rs` invuln assertion to count `PlayerHit`).
- **Game & Persistence (`src/`):**
  - `src/archways.rs`: architectural monolith exit archways with glowing turquoise (Chill) / amber-gold (Risk) portals when cleared, spinning reward orbs tinted from `.ron` definitions, and dropped-shell pickups when all 4 slots are full.
  - `src/player/mod.rs`: 3 orbiting translucent shield petals synced to `player.petals`.
  - `src/session.rs` & `src/persistence/mod.rs`: seamless archway transitions, clip expansion up to 4 slots (popping oldest shell when full), soft 0.52 s reset on `RunLost`, and zero-dependency atomic XDG auto-save/resume (`$XDG_DATA_HOME/live-shells/run.save`). Skipped during `--demo` / `--sandbox`.
  - `src/audio/mod.rs`: wired `PetalLost`, `PetalRegrown` and `RunLost`.

Open to verify during playtest:
- Clear the starting room, try both Chill and Risk exit archways, fight a Warden at depth 5, test quit/resume from the XDG save, and check the visual look of the orbiting shield petals and archway portals.
- Next (Phase 6): controller-navigable minimal Pause menu (volumes, Pixel Mode, Screenshake, Restart Run, Quit), final audit and `CONTENT_GUIDE.md`.

## Phase 4 handoff

Branch `phase-4` (branched from `phase-3` commit `c5a987b`; Phase 3 committed on `phase-3`, unmerged into `main` until requested).

Done:
- Pure-Rust real-time stereo DSP engine in `src/audio/dsp.rs` (zero external crates, zero audio files):
  - Per-region pentatonic scale (`region.scale.root_hz` + 5 rising semitones) with a 2.4 s ascending streak progression across hits, destroys and Perfect Catches.
  - Voices: `Fire` (180 -> 55 Hz sine drop + 15 ms band-passed click, brighter overtone on supercharged shots), `Karplus` (DC-removed Karplus-Strong plucked string/marimba burst for wall bounces and settles, scaled by impact speed), `FmBell` (2-operator FM bell with decaying modulation index for strikes, destroys, catches, Perfect Catches, deflections, recoveries and pickups), `Impact` (layered low-pass noise crunch + resonant body drop + optional shimmer for smashes, blasts, breaks and player hits), `RecallHum` (warm band-passed sweeping swell pitched to returning shell count), `Whoosh` (dash and chasm falls), and `Chord` (soothing pentatonic pad swell on `RoomCleared`).
  - Adaptive ambient procedural music engine (`src/audio/music.rs`) replacing the static drone:
    - Two slow, lower-register soundtracks focused on instruments that synthesize warmly in pure Rust: **Sunken Courtyard** (78 BPM, D major / Lydian) and **Amber Dusk** (84 BPM, A minor / Dorian).
    - Instruments: detuned felt piano (with soft felt-hammer thump and natural partial decay), mellow wooden marimba, shimmering vibraphone, deep cello/sub-bass, dark low-passed chord wash, distant canyon air and deep felt drum pulse inside a large dark temple/hall reverb (28 ms pre-delay) with a gentle 4.8 kHz master warmth rolloff.
    - Smooth real-time `tension` (`0.0` calm → `0.5` gentle pulse → `1.0` deep driving heartbeat) driven by alive foes, enemy shots, active shells and recent combat events.
    - Alternates tracks across regions and transposes gently relative to D with the region's scale.
  - Master bus: deterministic xorshift32 pitch humanization (±2–5%), equal-power stereo panning by arena-relative X, continuous stereo ping-pong canyon echo (`220 ms` L / `330 ms` R with warm low-pass cross-feedback), 32-voice cap with oldest-steal, smoothed gains and `tanh()` soft-clip limiter.
  - Unit tests covering pentatonic tuning, limiter bounds across cues, canyon echo tail, voice-pool cap, ambient bed range and adaptive tension energy lift.
- Bevy integration in `src/audio/mod.rs` using `AddAudioSource` + custom `Decodable` (`SynthStream` / `SynthDecoder`, 256-frame pull blocks):
  - Wired into `src/main.rs`.
  - Exposes `AudioMix` (`master`, `ambient`, `sfx`) ready for Phase 6 pause menu sliders; ducks gently while paused.
  - Tracks `session.region` changes to glide ambient chords and retune cues live.
  - Maps all `SimEvent` cues with a 30 ms per-shell bounce cooldown to prevent corner rattle.
  - Graceful headless fallback: command queue is bounded to 64 events so hosts without an audio device never leak entities or memory.

Open to verify during playtest:
- Listen live in fullscreen with headphones/speakers: balance between ambient bed, bounce Karplus pings, recall hum, blast thuds, canyon echo tail and `RoomCleared` chord.

## Phase 3 handoff

Branch `phase-3`. Keep it unmerged until Phase 3 is complete and the owner has playtested.

Done (checked in windowed `--demo` and `--sandbox` screenshots, not playtested):
- Pivoted from cel-shading/outlines to **Architectural Sunlit Ruins (PBR)** with a tall
  *Hades* / *Fez* / *Viewfinder*-inspired silhouette:
  - Removed inverted-hull outlines and `toon.wesl`/`light.wesl`; `Surface` is now Bevy PBR
    `StandardMaterial` with matte travertine, deep slate, brushed brass/bronze, glossy enamel
    shells and reflective mirror glass.
  - `Tonemapping::TonyMcMapface` + `DebandDither::Enabled` + cool `GlobalAmbientLight` fill +
    dynamic `DistanceFog` anchored beyond the back wall so the courtyard stays crisp while the
    sheer monolith plinth and distant spires dissolve into sunlit mist.
  - `src/shading/ground.wesl`: PBR-lit travertine flagstones with mortar seams, subtle brass
    inlay rings/axes, quintic gradient-noise wind-rippled sand (replacing sine-hash value noise
    to remove square notches), hairline stone cracks, recessed basin curbs, soft organic water
    caustics and ripple rings.
  - Tall cutaway monolith plinth descending 24 m beneath the courtyard with horizontal belt
    courses, carved vertical buttress pilasters, brass fascia trim, hanging vines, outer
    stepped ledges, corner obelisks crowned with amber sanctuary braziers, ruined colonnade
    lintels with draped cloth banners and hanging lanterns, planted terracotta urns, fluted
    octagonal pillars, basin stepping stones/spouts, distant multi-tiered aqueducts, beacon
    monoliths, radiating parapet causeway bridges and enclosing outer canyon citadel walls
    (`src/arena/mod.rs`). Every upright collision face stays aligned with the sim.
  - Resculpted all constructs, props, shells and the skater without cartoon googly eyes:
    Bastion Construct (crab), Obelisk Turret, Suspended Bronze Chime, Shard Automaton, faceted
    spire cluster, brass-banded monolith boulder, framed brass mirror, clean recessed chasm
    shaft, sunken bronze vent grate, counterweight trap, and tall cloaked hover-skater
    (`src/entities/models.rs`, `src/shells/mod.rs`, `src/player/mod.rs`).
- `src/vfx/`:
  - Tapered shell ribbon trails and ground-plane recall preview ribbons with animated chevrons
    on hot lines (`ribbons.rs`, replacing gizmo preview lines in `src/shells/mod.rs`).
  - Procedural particles (`particles.rs`): expanding dust puffs that hollow into rings, sparks,
    debris chunks, muzzle flares, catch bursts, dash rings and drifting sunlit motes
    (`environment.motes`).
  - Procedural domain-warped fBM cloud sea shader (`src/shading/clouds.wesl`,
    `src/vfx/clouds.rs`) with directional height-derivative self-shading, plinth contact mist
    and seamless horizon fade — zero polygon intersections and zero red abyss background edges.
  - Reactive swaying grass tufts (`foliage.rs`).
  - Pond ripple rings feeding `GroundUniform::rings` and `marks.w`, 30–50 ms hitstop via
    `Time<Virtual>::set_relative_speed` counted down with `Time<Real>`, and micro screen shake
    (`juice.rs`).
  - Spring-physics scarf ribbon on the skater (`src/player/mod.rs`).
  - Removed `#[allow(dead_code)]` on `mesh::Brush`, `Style::paint` and `Style::glow`.
- Post-processing (`src/camera/mod.rs`, `src/shading/post.wesl`): `Hdr`, `Msaa::Sample4`,
  selective `Bloom` (threshold 1.05, additive), subtle edge `ChromaticAberration`, and `Film`
  `FullscreenMaterial` scheduled after tonemapping (gentle micro-sharpening, filmic S-curve,
  cool-shadow/warm-highlight split toning, selective vibrance, golden upper-left sun wash,
  slate-tinted vignette and static film grain — tuned flicker-free after removing un-TAA'd
  SSAO, jittery DoF, unordered FXAA and 60 Hz grain animation).
- Pixel Mode toggle in the pause overlay (`P` / `Y`): renders `Camera3d` to a 640×360
  nearest-neighbor image shown by a `Camera2d` (`IsDefaultUiCamera`, `RenderLayers::layer(1)`),
  with letterbox-aware cursor mapping in `input::point` (unit-tested in `src/camera/mod.rs`).

Open to verify during playtest:
- Check the new PBR ruins, tall plinth, Pixel Mode toggle, recall preview contrast, scarf,
  grass, pond ripples, hitstop and shake live in fullscreen with a controller.
- `SPEC.md` section 3 still describes the earlier cel-shaded palette/outline aesthetic; update
  the spec once the owner approves this direction.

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
