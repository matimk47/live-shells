# Project Specification: Endless Kinetic Top-Down Shooter ("Live Shells & Recall")
**Target Stack:** Rust + Bevy (Linux, Controller-First Couch Game)

---

## 0. Autonomous Agent Operating Rules (READ FIRST)
1. **Inspect Environment Before Coding:** Check `rustc --version`, `Cargo.toml`, the exact installed `bevy` crate version (do NOT assume older Bevy APIs—verify module/component/material signatures against the installed version's docs/source), and Linux display/audio environment (`WAYLAND_DISPLAY`, `XDG_SESSION_TYPE`, Vulkan/GLES3 availability).
2. **Linux / Bevy Build Config:**
   - Set `[profile.dev]` `opt-level = 1` and `[profile.dev.package."*"]` `opt-level = 3` so gameplay runs smoothly in debug builds.
   - Keep default X11/Vulkan compatibility working out of the box; only enable `wayland` feature if verified cleanly on the host. Ensure graceful fallback handling and clear startup logs if audio or gamepad isn't attached.
3. **Never Build Everything in One Pass:** Follow **Phases 0–6** strictly in order. After each phase, run `cargo check`, `cargo test`, fix every error/warning in your code, and update `PROGRESS.md` with what works and any temporary assumptions.
4. **Decouple Core Logic for Testing:** Put pure math, swept collision, shell state machine, content schema validation, and generator logic in engine-light modules testable with `cargo test` without opening a window.
5. **No External Binary Assets Required:** All geometry, shaders (WGSL), textures/noise, animations, and procedural audio buffers must be generated in code/shaders or loaded from human-readable `.ron`/`.json` content files.

---

## 1. Core Vision & Non-Negotiable Pillars
- **Vibe:** Chill, sunlit, unwinding couch game with a hypnotic flow state. Easy to launch (<1–2s to live control), zero anxiety about quitting mid-run.
- **Genre:** Top-down 2.5D twin-stick kinetic shooter with endless seamlessly stitched procedural clearings and light non-scaling roguelike sidegrades.
- **Skill Ceiling Philosophy:** Infinitely high *human mechanical skill ceiling* (geometry, spacing, momentum, bank shots, lining up crossfire recalls, timing catches)—**NOT** faster input mashing or twitch bullet-hell spam.
- **Zero-UI Gameplay:** No floating damage numbers, no text cards, no ammo HUD, no health bar, no minimap. Communicate *everything* diegetically in the world. Only a minimal Pause menu is allowed for settings/quit.
- **Fixed Power Budget (No Infinite Scaling):** Player clip size and HP stay capped; upgrades are **behavioral/physics sidegrades**, never `+10% damage` bloat.

---

## 2. Core Gameplay Mechanics & Exact Edge-Case Rules

### Controls (Controller-First via Bevy Gamepad/`gilrs`, + KBM Fallback)
- **Left Stick / WASD:** Smooth hover-skate movement with pleasant inertia/drift (responsive curve carving—not robotic instant stop, not uncontrollable ice).
- **Right Stick / Mouse:** Aim direction with **soft aim magnetism / generous couch assist** (gentle cone correction toward targets/hazards—configurable, never hijacks intentional bank shots).
- **RT / Left Click:** Fire the **next shell** in the fixed-size orbiting clip. Applies subtle satisfying recoil kickback.
- **LT / Right Click:** **Magnetic Recall.** Pulls active shells straight back toward the player's current position in sweeping lines, slicing through every enemy/hazard along the path. Holding briefly shows faint ground recall preview lines (turning crisp/bright whenever a path intersects an enemy or hazard).
- **A / Space (Optional Light Boost):** Subtle short skate-dash / drift trim with cooldown ring on player's feet; also triggers **Perfect Catch** timing window if tapped just as a returning shell arrives.
- **Start / Esc:** Toggle minimal Pause overlay.
- **F1 (Debug):** Toggle built-in Sandbox/Dev Test Room.
- Apply clean radial stick deadzones (~0.15) and input buffering (~120ms) for fire/recall/dash.

### Shell State Machine (Exact Rules)
Every shell follows: `IDLE_ON_PLAYER` → `LAUNCHED` → `FLYING` → `SITTING` → `RECALLING` → `CAUGHT` (`→ IDLE_ON_PLAYER`).
- **Fixed Clip Size:** Start with **3 shells**, cap at **4 slots** (never infinite). Shells visually orbit/hover near the player; the *next-to-fire* shell hovers slightly larger/brighter by the muzzle. Firing order matters for synergies.
- **Bounce & Settle:** Shells ricochet cleanly off angled walls/pillars with surface normal reflection. After `max_bounces` or dropping below `min_speed`, transition smoothly to `SITTING` (hovering, softly humming with a vertical ground contact shadow).
- **No Lost Ammo:** If a shell hits a pit/boundary/failsafe timeout, it gently stops along the playable edge rim or arcs smoothly back to `SITTING` inside bounds. Never destroy or trap a player's shell.
- **Recall Safeguards:**
  - Ignore shells fired less than ~0.18s ago so accidental double-taps don't swallow shots.
  - **Swept Segment Collision:** During `FLYING` and especially fast `RECALLING`, test continuous swept line-circle / capsule intersections (`prev_pos -> curr_pos`) so high-speed shells **never tunnel** through enemies, crystals, mirrors, or switches.
  - **Perfect Catch:** If a recalling shell enters the catch radius within the timing window of a player dash/tap (or cleanly aligned skate pass), it flashes, plays a crisp ascending harmonic chime, and briefly supercharges its next launch (faster speed + bright gold core).

### Health, Forgiveness & Camera
- **Diegetic Health:** Player has **3 orbiting translucent shield petals/rings**. Taking a hit shatters 1 petal + triggers a forgiving ~450ms slow-mo ripple + brief invulnerability so new players never panic-lose multiple hits instantly.
- **Recovery:** Clearing a clearing smoothly without taking damage (or pulling off a 3+ enemy single-recall skewer) gently regrows 1 missing petal.
- **Pit/Hazard Safety:** Player cannot instantly die by slipping off a cliff edge; apply a soft glowing hover-cushion pushback (enemies *can* still be knocked off cliffs!).
- **Camera:** Tilted ~55° perspective or near-orthographic 2.5D camera. Frame compact clearings mostly in full view so sitting shells stay visible; add subtle spring-damped aim look-ahead and mild dynamic zoom-out if shells sit near arena edges.
- **Restart & Persistence:** When the last shield petal shatters, glide gently to a halt, fade softly (<0.6s), and reset to the Region 1 starting archway—first stick/trigger input starts immediately. Auto-save active run state (region index, clearing count, equipped shells/mods, best streak/depth) as JSON/RON under the Linux XDG data directory (`$XDG_DATA_HOME/<game>/` or `~/.local/share/<game>/`) upon every clearing transition so closing the window loses zero progress.

### Seamless Procedural Clearings & In-World Choices
- Zero loading screens or boxed doors. Clearings are open geometric arenas stitched together by short curved canyon/bridge passages.
- When the last enemy in the active clearing is defeated: warm harmonic chord plays, ambient light blooms briefly, and **2–3 stone archways open ahead**.
- **Self-Demonstrating Pedestals (No UI Text):** Each exit archway holds a floating glowing **Shell** (or **Barrel/Frame Mod** after a Warden). Each pedestal continuously runs that item's live `demo_behavior()` loop right there in the world (e.g., Prism fires a tiny spark that splits off a stone post; Vortex gently pulls nearby dust/pebbles; Tether arcs electricity between two miniature posts).
- Skating through an archway (or shooting its pedestal from afar while passing) equips it. If all 4 shell slots are full, the **oldest shell physically pops out onto the ground** behind you so you can grab it back before leaving if you change your mind.
- **In-World Risk vs. Chill:** At least one archway leads to an open/bright clearing (breezier pacing); another may look narrower/amber-lit (tighter bounce corridors, richer hazards, rarer shell/mod weights).
- **Endless Progression Without Stat Bloat:** As region count increases, scale challenge via **enemy composition, trickier cover/mirror geometry, layered telegraph rhythms, and optional hazard density**—keep HP/damage tightly bounded so skilled positioning always dominates.

---

## 3. Art Direction, Lighting & Shaders ("Architectural Sunlit Ruins")
**Style:** Crisp, sunlit PBR top-down 2.5D architectural ruins inspired by *Hades*, *Fez*, and *Viewfinder*. Zero noisy photographic textures or hand-drawn pixel sprites—100% procedural beveled/monolithic geometry, brass inlays, tall cutaway plinths descending into a procedural cloud sea, long directional shadows, and expressive WGSL/WESL shaders.

**Readability Contrast Rule:**
- Environment/ground/walls = muted matte travertine, limestone, terracotta accents, and deep slate shadows.
- Interactive elements (player, shells, enemies, hazards, telegraphs) = crisp, high-contrast saturated tones with glossy enamel/brass detail and bright emissive cores.

**Initial 3 Region Palettes (Smoothly interpolated on Sanctum transitions):**
1. **Region 1 — Sunlit Sandstone Canyon:**
   - Ground `#E8D5B5`, Walls `#B86B4B`, Top Bevels `#DF9F7A`, Shadows `#484A6A`, Shallow Water `#5BA4A4`, Player Ivory `#FAF7F0`, Active Shell Turquoise `#2EE6D6`, Recall Coral-Gold `#FF7B54`.
2. **Region 2 — Sunken Jade Oasis:**
   - Ground `#D8DDD0`, Moss-Stone Walls `#5F7A6B`, Top Limestone `#A6B5A3`, Water `#3E9B9D`, Shadows `#253B45`, Accents `#E8F1C5`.
3. **Region 3 — Twilight Basalt & Salt Flats:**
   - Ground `#DCE0EA`, Basalt Walls `#3C4050`, Brass Trim `#C9A45C`, Shadows `#544B6E`, Lantern Amber `#FFB347`, Enemy Telegraph Rose `#F26C6C`.

**Required Shaders & Procedural Visual Polish:**
- **Sunlit PBR + Dynamic Distance Fog:** One strong directional sun with `Tonemapping::TonyMcMapface`, cool slate `GlobalAmbientLight` fill, and distance fog synced to the region mist color so the courtyard stays sharp while the sheer monolith plinth and distant aqueducts/citadel walls dissolve into sunlit mist.
- **Long Directional Shadows + Contact Shadows:** Consistent crisp tinted shadows from walls/pillars/characters, plus soft vertical contact shadows beneath every hovering shell and airborne enemy so ground alignment is crystal clear.
- **Procedural World-Space Ground & Cloud-Sea Shaders:** PBR ashlar travertine flagstones with mortar seams, brass inlays, compass medallion, quintic gradient-noise wind-rippled sand, hairline stone cracks, recessed basin curbs, soft organic water caustics, concentric ripple rings, and a seamless layered domain-warped fBM cloud sea surrounding the arena plinth.
- **Diegetic VFX:** Tapered glowing ribbon trails behind shells, ground-plane Recall preview ribbons with animated chevrons on hot lines, flowing spring-physics scarf on the player, drifting pollen/sand motes, reactive swaying grass tufts, expanding dust puffs on hard turns/dashes/blasts, and crisp 30–50ms hitstop + gentle micro screen-shake on multi-kills/shatters.
- **Post-Processing:** `Msaa::Sample4`, selective additive bloom (emissives only), subtle edge chromatic aberration, gentle unsharp mask, filmic S-curve, cool-shadow/warm-highlight split toning, selective vibrance, warm sun wash, slate-tinted vignette, and static fine film grain. Keep an optional **Pixel Mode toggle** in the Pause menu rendering to a crisp `640×360` low-res target with nearest-neighbor upscaling (*A Short Hike* aesthetic).

---

## 4. Procedural Audio System (Flow-State Soundscape)
- Synthesize clean PCM sound buffers in Rust on startup (or tiny real-time DSP) so zero external audio files are needed.
- **Per-Region Musical Key:** Every `RegionDefinition` defines a pentatonic scale + root frequency. Enemy bell hits, shell bounces, crystal shatters, and Perfect Catches pick ascending notes from that scale during active streaks.
- **Key Audio Cues:** Soft ambient wind/pad bed; tactile muted mechanical *thwack* on shell fire; gentle pitch-shifting glass/stone ping on wall bounces (volume scaled by speed); warm rising resonant hum on Recall; bright harmonic bell chime on Perfect Catch; crunchy low-end thud on boulder/crystal impacts; warm soothing chord on clearing completion.
- Handle missing/headless audio gracefully without panicking.

---

## 5. Extensible Data-Driven Architecture (Arbitrary New Content)
Design so adding new regions, shells, mods, hazards, enemies, shapes, stamps, or wardens requires **zero edits to core game loop logic**.

### Universal Physics Verb & Tag Contract (No Pairwise `if` Hacks!)
Every interactive entity exposes a small universal tag set and responds to standardized impulses:
- **Tags:** `bouncy`, `conductive`, `breakable`, `explosive`, `movable`, `heavy`, `magnetic`, `reflector`
- **Verbs/Events:** `apply_force(vec2)`, `apply_damage(amount, source)`, `apply_shock(power)`, `trigger_bounce(normal)`, `pull_toward(pos, strength)`
- Never write hardcoded checks like `if shell == "tether" && hazard == "water"`. Drive cross-interactions solely through tags/verbs/events.

### Auto-Loaded Content Layout (`assets/content/`)
- `/regions/*.ron` — pure data: palette hexes, shader params (ripple, cracks, friction, fog, sun angle, particles), pentatonic scale, arena shape pool, hazard/enemy/warden/shell/mod weighted pools.
- `/shapes/*.ron` — arena geometry silhouettes (`wide_basin`, `canyon_bend`, `twin_islands`, `pillar_ring`, etc.).
- `/stamps/*.ron` — small pre-validated geometric setpieces (e.g., crystal cluster + boulder, prism mirror triangle).
- `/shells/*.ron` + modular Rust lifecycle hook registry keyed by `behavior_id`:
  - Hooks: `on_fire`, `on_bounce`, `on_hit`, `on_settle`, `on_recall_start`, `on_recall_tick`, `on_catch`, and **`demo_behavior(pedestal)`** for automatic zero-UI pedestal previews.
- `/mods/*.ron` — Sanctum Barrel/Frame sidegrades hooking globally into launch/bounce/recall/catch/room-clear events.
- `/hazards/*.ron`, `/enemies/*.ron`, `/wardens/*.ron` — self-contained data + registered behavior IDs.
- **Startup Registry Validator:** Validate all ID references, hex colors, and weights on boot with clear logs/unit tests.
- **F1 Sandbox / Dev Room:** Instant toggleable testing arena to switch any Region palette live, spawn any Shell/Mod/Hazard/Enemy/Warden, and inspect physics tags/recall rays/tweak sliders.

---

## 6. Initial Content Roster
- **3 Regions:** Sunlit Sandstone Canyon, Sunken Jade Oasis, Twilight Basalt & Salt Flats.
- **6 Shells:**
  1. `kinetic_standard` — clean crisp ricochet, balanced speed/feel.
  2. `heavy_slug` — low bounce, huge knockback/mass (sends boulders & enemies flying).
  3. `tether_shell` — links glowing conductive wire to the next fired shell; recalling drags a slicing beam across the arena (also triggers `conductive` objects).
  4. `prism_shell` — briefly splits into 3 light shards on first bounce.
  5. `vortex_shell` — gentle low damage; pulls nearby `movable`/enemies inward while `SITTING`.
  6. `arc_shell` — subtly curves sideways based on player lateral skate velocity.
- **4 Sanctum Frame/Barrel Mods (Sidegrades):**
  1. `curved_recall` — Recalling shells curve gently along your movement arc.
  2. `superheated_bounce` — First wall bounce boosts shell speed & damage tier slightly.
  3. `wide_catch` — Generous Perfect Catch window + brief speed pulse on catch.
  4. `catch_shockwave` — Catching a shell emits a soft defensive knockback ring.
- **6 Exploitable Environmental Hazards:**
  1. *Resonant Amber Crystals* (`breakable`, `explosive` — radial shockwave chain reactions).
  2. *Rolling Stone Boulders* (`movable`, `heavy`, `bouncy` — pool-ball crushing physics).
  3. *Angled Prism Mirrors* (`reflector` — clean sharp trick-shot bounces/splits).
  4. *Cracked Cliffs / Chasms* (punt enemies off edges; soft hover guard for player).
  5. *Thermal Vent Geysers* (rhythmic puffs; supercharges passing shells, lifts/stuns enemies).
  6. *Breakable Stake / Rope Traps* (shoot glowing knot to release swinging/falling stone slab).
- **4 Enemy Archetypes (Calm, Sculptural, Readable):**
  1. *Stone Sentinel Turret* (thin dust-line laser telegraph, slow geometric shot).
  2. *Sliding Shield-Crab* (front-armored; rewards bank shots, recalls from behind, or boulders).
  3. *Drifting Bell-Drone* (floats musically; clean kills drop brief shield-charge shimmer).
  4. *Herding Pebble-Bot* (slow cluster mover begging to be skewered or bowled over).
- **3 Region Minibosses ("Sanctum Wardens" — ~30–60s setpieces after every 4–5 clearings):**
  1. *The Bastion Crab* (rotating shield plates; use angled pillars, rear recalls, or arena boulders to crack plates).
  2. *The Twin Pendulums* (two linked jade bells over a pond; slice/shock both in one sweep to finish them).
  3. *The Prism Weaver* (hovering diamond generating rotating mirror walls; turn its mirrors back on it).
  - *Reward:* Restore 1 shield petal, smoothly transition biome palette into next region through 2 grand exit archways holding rare self-demonstrating Shell/Mod pedestals.

---

## 7. Minimal Pause UI (ONLY UI Allowed)
- Triggered by `Start` / `Esc`: semi-transparent calm slate scrim with clean minimal typography & controller focus navigation:
  - **Resume**, **Master / Ambient / SFX Volume**, **Pixel Mode (Off / On)**, **Screenshake (On / Reduced / Off)**, **Restart Run**, **Quit**.
- Optional ultra-subtle run-depth/best-depth glyph number shown *only* inside Pause or gently on soft restart screen.

---

## 8. Phased Autonomous Execution Plan
Complete strictly in order. Pass `cargo check` and `cargo test` at every phase gate, and record status in `PROGRESS.md`.

- **Phase 0 — Bootstrap & Audit:** Inspect toolchain/Bevy version/Linux deps; configure fast dev profiles; scaffold clean module folders + `assets/content/` schema; add `PROGRESS.md`.
- **Phase 1 — Core Graybox & Physics Tests:** Tilted 2.5D camera, hover-skate player + KBM/gamepad controls, walls/pillars, orbiting 3–4 shell clip, continuous swept collision, Recall preview rays + LT Recall + Perfect Catch, dummy targets, and `F1` Sandbox Room. Write unit tests for bounce math, swept recall hit detection, and no-lost-ammo bounds recovery.
- **Phase 2 — Extensible Content Registry & Core Verbs:** Implement universal tag/verb trait bus, `.ron` loader + startup validator (with unit tests), `ShellDefinition` lifecycle hooks + pedestal `demo_behavior`, all 6 shells, 4 enemies, 6 hazards, and 4 frame mods.
- **Phase 3 — Art Direction, Shaders & Juice:** Extruded beveled low-poly geometry, custom WGSL stepped toon shader + outlines + procedural ground ripples/caustics, crisp directional shadows + contact shadows, ribbons, spring scarf, particles, swaying grass, hitstop, optional `640×360` Pixel Mode toggle.
- **Phase 4 — Procedural Audio:** Rust procedural PCM audio buffers, per-region pentatonic scales, wind/ambient bed, fire/bounce/recall/catch/shatter/chord cues, graceful headless fallback.
- **Phase 5 — Seamless World Stitching, Wardens & Persistence:** Procedural clearing generator (shapes + stamps + exit archways + self-demoing pedestals + risk/chill forks), 3 Region palettes with smooth Sanctum transitions, all 3 Sanctum Wardens, diegetic shield petals/recovery, instant boot/restart, XDG auto-save/resume.
- **Phase 6 — Pause Menu, Polish & Verification:** Minimal controller-navigable Pause overlay, aim-assist/deadzone tuning, final code audit (zero hardcoded pairwise hacks, zero warnings, verify `cargo test` + verify adding a dummy 4th test Region `.ron` loads cleanly with zero code changes—then document how to add new Regions/Shells/Hazards/Wardens in `CONTENT_GUIDE.md`).

---

## 9. Locked Technical Details, Tuning Constants & Audio Recipes (Overrides Any Ambiguity Above)

### World & Engine Baseline
- **Perspective:** True Bevy `Camera3d` (XZ = playable ground plane, Y = up). Telephoto tilted camera (~54° pitch, ~36° FOV, distance ~34m) so vertical walls show crisp thickness while bounce angles stay near-orthographic.
- **Exact Scale Ratios (World Units ≈ Meters):**
  - Clearing playable radius: `14.0–18.0m` (fits cleanly in frame; subtle zoom-out up to `1.2×` if active shells spread wide).
  - Minimum archway doorway width: `4.5m`; minimum gap between any two solid obstacles: `3.2m` (prevents player/boulder wedging).
  - Player collision radius: `0.6m`; max skate speed: `11.0 m/s`; accel: `42.0 m/s²`; smooth glide damping so stopping takes ~`0.25s`. Light dash: `19.0 m/s` for `0.18s` (cooldown `0.85s`).
  - Shells: radius `0.35m` (visual mesh slightly larger for couch readability); launch speed `28.0 m/s`; recall ramp `24.0 → 48.0 m/s`; post-fire recall lockout `0.18s`; Perfect Catch window `0.22s`; max bounces `4` (or speed < `5.0 m/s` → `SITTING`).
- **Combat Fairness:**
  - Enemy spawn clearance from entrance archway: `>= 9.0m`.
  - Enemy laser/shot telegraphs: `0.85s–1.20s` readable visual cue before firing.
  - Enemy projectiles travel calmly (`8.5–13.0 m/s`) and **can be destroyed/sliced by moving shells or Recall lines**.
  - *Twin Pendulums* anti-stalemate: a downed bell stays inactive for `4.5s` (with rising audio/visual reform cue) before reviving.
- **Memory & Transitions:** Keep at most **2 clearings loaded** (`current` + `previous` bridge). Once the player crosses into the new clearing, close the trailing gate softly and despawn the previous clearing's entities. Quitting inside a Warden room resumes cleanly right outside that Sanctum archway.
- **Controller Polish:** Include subtle gamepad rumble/haptics on shell fire, boulder smash, crystal chain, Perfect Catch, and shield break (gracefully no-op if unsupported/disabled).

### Shader & Rendering Priority (Avoid Getting Stuck)
1. **Must-Have:** Clean `StandardMaterial` or simple custom shader with directional sun lighting, crisp shadows + contact shadows under floating objects, tinted palette lerping, ribbons, and ground-plane recall preview rays.
2. **Polish Pass:** Procedural sand-ripple / Voronoi-crack / water-caustic ground shader, stepped toon shading, spring-physics scarf, ambient motes, swaying grass.
3. **Optional Bonus:** Silhouette outlines, selective bloom, subtle grain, and `640×360` nearest-neighbor Pixel Mode (keep isolated behind Pause toggle so failure to compile on an unusual GPU backend never breaks the core game).

### Procedural Audio Architecture (No External Crates Needed)
- Implement pure-Rust synthesis rendered into PCM buffers and played via Bevy's built-in `AudioSource` / custom `Decodable` trait (`app.add_audio_source`) — avoid pulling fragile third-party audio plugins unless version compatibility with installed Bevy is confirmed.
- **DSP Building Blocks (Never Use Raw Unfiltered Sine Beeps):**
  - *Shell Fire:* Low sine pitch drop (`180 → 55 Hz`) + 15ms band-passed noise click + fast exponential envelope.
  - *Wall Bounces:* Karplus-Strong plucked string/marimba burst tuned to the active chord (volume scaled by impact speed).
  - *Bell-Drone / Hits / Perfect Catch:* 2-operator FM bell synthesis (carrier + slightly inharmonic modulator with decaying modulation index) snapped to the active Region's pentatonic scale, climbing in pitch across streaks.
  - *Crystal Shatter / Boulder Thud:* Layered low-pass noise crunch + resonant body tone.
  - *Recall Hum:* Warm band-passed sweeping resonant swell pitched to number of returning shells.
  - *Ambient Bed:* 3–4 detuned low-pass triangle/sine voices playing gentle open chords (slow 12–16s crossfade + gentle band-passed wind noise).
  - *Master Polish:* Slight pitch humanization (`±3–5%` on percussive hits), stereo pan by screen X, lightweight stereo feedback delay (`220ms`/`330ms`) for canyon echo, and `tanh()` soft-clip limiter so multi-kills never clip.
- **Smoke-Test Safety:** Support `--smoke-test` CLI flag (or headless unit test suite) that validates all `.ron` content files, runs N simulation steps of player movement + firing + recall + clearing generation without panics, and exits cleanly with status 0.
