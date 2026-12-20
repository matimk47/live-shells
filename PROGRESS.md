# Progress

| Phase | Status |
|---|---|
| 0: Bootstrap and audit | Done (2026-12-18) |
| 1: Core graybox and physics tests | Done (2026-12-18); owner playtested: "works well" |
| 2: Content registry and core verbs | Done (2026-12-18); owner playtested: "fine" |
| 3: Art, shaders and juice | Done (2026-12-18); owner approved ("Its fine so lets continue") |
| 4: Procedural audio | Done (2026-12-18); owner approved ("These are good") |
| 5: Seamless world stitching, wardens and persistence | Done (2026-12-19); owner approved ("Continue to the next phase") |
| 6: Pause menu, polish and verification | Done (2026-12-19); owner approved ("Yeah it feels fine") |

## Entity models (2026-12-20)

- Redrew the skater, six enemies, six hazards, practice target and three Wardens in the
  matte, faceted style. The Wardens have their own looks in the content files. The Bastion
  has only its rotating armour, the Pendulums are jade bells and the Weaver is a suspended
  diamond. Guard and Bastion plates end at the simulated angles.
- After the close-up review, the skater wears a peaked hood and casts with open hands.
  Both wrists follow the primed shell's idle motion and spread farther apart for the Heavy
  Slug. The elbow solve keeps each sleeve at a fixed length. The scarf follows the collar.
- Shots alternate hands. The leading wrist flicks up as the fingers fan out, curl and
  reopen. The other hand sweeps out and tucks in by the ribs. With an empty clip the lead
  palm stays raised for recall. The torso twists and rocks back over the runners, with
  stronger recoil for heavy or supercharged shots. Rapid shots start from the current pose.
- When the player holds recall, the skater extends an open palm once a shell can return.
  On release the fingers hook and the shoulder pulls back, guiding the return with the
  other hand. A tap includes a short reach. Both hands cushion a catch, then sweep high
  and open with the gold burst on Perfect Catch. A late upgrade blends from the catch
  already in progress. These gestures follow the simulation without changing catch timing.
- All seven shells share their cuts and frames with the rewards above the gates. Reworked
  projectiles, shards, pickups, shield petals and the trap rigging. The Prism shot points
  along its velocity and the slab keeps its shape when it falls. Updated planters, statues
  and amphorae. Collision, damage and pacing are unchanged.
- The model builder uses the arena's mesh welding to draw rigid parts together by material.
  Added tests for tip geometry, face winding, shield edges, arm reach, finger motion and
  firing again during recovery, plus held and tapped recall, late Perfect Catch and
  overlapping catches. The full gate passed with 195 tests.
- Checked the roster in staged headless screenshots by day and night, in Pixel Mode and
  8-Bit Mode. Recorded both hands firing with Kinetic and Heavy Slug, plus a normal
  recall and Perfect Catch with Kinetic. Checked fights, gates and props from the normal
  demo camera. No manual playtest or frame-time benchmark.

## Releases for Linux, Windows and macOS

Asked for by the owner (2026-12-19):

- `.github/workflows/release.yml` builds all three on a `v*` tag and leaves a **draft** release
  to check and publish; a manual run only builds. `packaging/package.sh` packs each platform
  (static C runtime on Windows, a universal ad-hoc-signed `.app` on macOS) and smoke-tests the
  packed game with the source `assets/` hidden. Windows and macOS runs also take a screenshot.
- Saves and settings now go to `%APPDATA%` on Windows (they were lost before, as `HOME` is
  unset) and `~/Library/Application Support` on macOS.
- The Windows runner draws on its CPU: its screenshot takes about five minutes and is not
  required for the draft.
- Builds are not code-signed or notarised, and the repo is private, so only people with access
  to it can see the releases.
- **v0.1.0 is published** (from `524ca64`). Full gate passed (**187 tests**); each build passed
  the smoke test on its own system, and the Windows and macOS screenshots drew correctly. Not
  yet played on real Windows or Mac hardware.

## The view on groups, doors that light up

Asked for by the owner (2026-12-19), who found the lean towards a last foe very useful:

- **The camera leans towards where the foes are thickest,** not only towards the last one. A
  foe counts for far more the more others stand by it and the nearer it is, so a group beats a
  straggler and two equal groups on opposite sides leave the view level. Minibosses as before.
- **Doors light up instead of popping in:** after a beat, the lintel strip runs out, the floor
  marks unroll, the veil pours down with sparks, the orb swells and the demo unfolds, each door
  starting a moment after the last (about 1.5 s in all). Doors can be used from the start, and
  ones found already open are not animated.
- **Upgrades stay.** The owner wants to keep the idea, so the frame mods are not to be deleted.
- Full gate passed (**187 tests**). Checked in a headless recording; not playtested.

## Upgrades off the doors, demos in front

Asked for by the owner (2026-12-19), after the pass below fixed the wrong door entry:

- **Doors no longer offer frame mods.** The "duplicated Kinetic" was the rainbow orb after a
  Warden: a frame mod, demonstrated on plain shells, and at the first Warden the clip grew on
  the same step, so what arrived was a Kinetic. Warden doors now offer shells like any other.
- **Curved Recall is back at the doors.** Removing it was the wrong reading of the request.
- **Door demos draw over everything** (`shading/on_top.wesl`): the column behind each gate
  covered part of them.
- Full gate passed (**186 tests**). Compared headless screenshots of six rooms before and
  after; not playtested.

## Vision, video options and two fixes

Asked for by the owner (2026-12-19):

- **The popped shell is gone.** A shell reward that replaces one no longer drops the old one as
  a gem to take back.
- **One plain shell at the doors.** Curved Recall was taken off them by mistake (see above).
- **A bullet "turning into" Kinetic** had two causes found by reading the code. Skating over
  the gem put an old Kinetic back, and while shells flew home the mark sat on one that a shot
  would not fire. The mark is now always on the shell a shot would fire.
- **The camera leans** halfway, and at most half a screen, towards the last foe or a Warden
  (both Twins count as one spot), or towards the open doors once a room is clear
  (`sim/src/framing.rs`).
- **Video Options** is its own page of the pause menu: Pixel Mode, 8-Bit Mode, Screenshake and
  Frame Cap. Its choices are kept between launches (`src/settings.rs`).
- **8-Bit Mode** draws the world at 320×180 in 252 dithered colours; the HUD and menus stay
  sharp. It and Pixel Mode switch each other off.
- **Frame Cap** takes a typed number; left and right step through the usual ones, and empty
  means no cap.
- Full gate passed (**185 tests**). Checked in headless screenshots, not playtested.
- To judge in play: how far the camera should lean, and whether the mark moving left as
  recalled shells land reads well (an earlier report was that it jumped about).

## 240 fps

The owner asked for a stable 240 fps (2026-12-19). The monitor here tops out at 180 Hz.

At 2560×1440 (headless, dev profile) the game went from 131 to 189 fps to about 280 to 380.
Median frames take 2.6 to 3.5 ms and the 99th percentile is 3.0 to 4.5 ms, against a budget of
4.17. The tail moves by several tenths of a millisecond between runs of one build, with whatever
else the machine is doing, so it is not a guarantee. It was the CPU that limited it, mostly the
render thread: a release build, or turning MSAA off, made little or no difference.

Rules that keep it so:

- **Never rewrite a material every frame.** Bevy then treats every mesh wearing it as changed,
  which was nearly half of each frame. `recolor` paints only when a colour changes (a new region,
  the lamps coming on), and a test holds it to that. So a new region's colours now switch at once,
  under the curtain, while light and haze still ease.
- **Arena parts that never move are welded** into one mesh for each material (`Builder::add` and
  `add_stone` do this). An island is welded on its own, as it drifts.
- **Plants are rebuilt in four slices,** one a frame.
- Measure with `--bench` (below) and alternate old and new builds several times.

## Rooms with a purpose

The owner asked for room generation "with purpose and reason", maybe with destructible
decoration, and said to take the time to get it right (2026-12-19).

- **Rooms are places that had a job** (`assets/content/shapes/`): gatehouse, bazaar, quarry,
  barracks, cloister garden, foundry, cistern, crypt, observatory, and a hall for each Warden.
  The outline, cover, paving and clutter follow the job. They replace `canyon_bend`,
  `twin_islands`, `pillar_ring` and `cloister_maze`; `wide_basin` is now the practice yard.
- **Generation** (`worldgen.rs`): a run opens on the gatehouse, then shuffles the region's rooms
  and never repeats one back to back. Each room's plots take one of several setpieces and half of
  all visits are mirrored. Hazards go only to spots set out for them, and squads to posts that
  suit them: turrets at the back, crabs at chokes, drones over water, chargers with a run-up.
- **Breakable clutter** (13 kinds, about 50 to 100 a room): shells, enemy shots, lasers, blasts,
  a moving skater and flung bodies smash it. It blocks nothing, draws no aim assist and scores
  nothing. Braziers and candles light their corner at night until broken.
- **Landmarks:** pillars can be statues, trees, furnaces, loading stages, wells or rock; walls can
  be hedges, tombs or shop counters. Collision is unchanged by the look.
- The entry banner names the room.
- Fixed on the way: neighbouring seeds gave near-identical first draws, so variety was lower than
  it looked.
- Full gate passed (**172 tests**). With its meshes merged by colour, clutter costs under 1 ms
  a frame (135 to 165 fps at 1080p, headless, dev profile). Checked in headless screenshots, including a
  forced blast and a scripted fight; not playtested by hand.
- To judge in play: whether there is too much clutter, whether breaking it on a plain skate-past
  feels good, the sound of it, and whether tree crowns hide anything that matters.

## Visual overhaul

All spec phases are done and merged into `main`, which is where work continues. The owner found
the game played fine but the look "wouldn't make one want to play this game", gave permission to
change anything, and then said the style was inconsistent across objects and textures.

The look is now one thing, **a matte, faceted low-poly diorama**. Rules for anything new:

- Flat colour per face or stone. No grain, speckle or fine noise textures.
- Everything is matte. Nothing is glossy or metallic.
- Ice, water and crystal are built from the same flat facets.
- Glow marks what matters in play (shells, shots, foes, hazards, breakable walls, doors).
  Lanterns at night are the exception.

Done (2026-12-19):

- **Surfaces:** floor, water, walls, ground patches, portals, vents and edition shaders rebuilt
  from flat facets. Cracked walls are uneven rubble with glowing fissures. All materials matte.
- **Colour and light:** region palettes repainted, a fill light from the camera side so upright
  faces are not black, gentler post-processing, and a slower day cycle (210 s, was 90).
- **Scenery:** floating islands, stars and mist in the drop below the arena, replacing the
  causeways, distant arches and canyon walls. New plants between the stones.
- **Effects:** halos and floor pools of light (`src/vfx/glow.rs`), longer comet trails.
- **Camera and UI:** slightly closer camera, new title screen and HUD, UI scales with the window
  height, and a short fade from black that hides the floor shader compiling.
- Fixed an older bug: off-screen markers bunched in the top-left corner in Pixel Mode.
- Full gate passed (**158 tests**). About 137 fps at 2560×1440 on the RTX 4070 SUPER (headless,
  dev profile). Checked in still screenshots only, not playtested in motion.

Owner bug reports after the overhaul, both fixed (2026-12-19):

- **Tether did nothing from some slots:** its wire only ran to a shell fired after it. It now
  falls back to the one fired before, and runs to the skater when it is the only shell in the
  clip, which a first-door pickup could leave it as. Two Tethers still share one wire.
- **Curved Recall bent every recall:** it was a frame mod behind a door orb that looked like any
  shell. It is now a shell (`curved_shell`, white) and only its own recall bends. A saved run
  that had the mod loses it.

## Phase 6 handoff

Branch `phase-6` (branched from `phase-5` commit `8a6bd97`).

Done:
- **Minimal controller-navigable Pause menu (`src/ui/mod.rs`):**
  - Calm slate scrim with ivory/brass/turquoise panel and zero gameplay UI outside Pause.
  - Rows: `Resume`, `Master Volume`, `Ambient Volume`, `SFX Volume` (5% steps wired to `AudioMix`), `Pixel Mode` (`Off`/`On`), `Screenshake` (`On`/`Reduced`/`Off` wired to `Shake::scale`), `Restart Run` (calls `Session::reset_run`), and `Quit`.
  - Subtle `Depth · Best` footer shown only inside Pause.
  - Full keyboard, gamepad (D-pad, Left Stick with repeat, `A` confirm, `B`/`Start`/`Esc` resume, `P`/`Y` Pixel Mode, `Q`/`Select` quit), and mouse hover/click support using Bevy 0.20.1 `On<PointerOver>` / `On<PointerClick>` observers (zero deprecated `Interaction` / `Button` APIs).
  - Mouse cursor automatically becomes visible while paused (`src/input/mod.rs`).
  - Soft full-screen ease-in-out fade scrim (`LostFadeScrim`) tied to `session.run.lost_fade` / `RESET_FADE_SECS` on `RunLost`.
- **Polish & code audit:**
  - Fixed `Shake::default()` in `src/vfx/juice.rs` to default `scale` to `1.0`.
  - Removed hardcoded `"prism_mirror"` / `"amber_crystal"` IDs from Warden room generation in `crates/sim/src/worldgen.rs` — flanking hazards now resolve via `Tag::Reflector` and `Tag::Explosive`.
  - Cleaned stale Warden comment in `crates/sim/src/registry.rs`.
  - Audited `crates/sim/src/` and `src/` — zero pairwise entity ID checks.
  - Added `dummy_fourth_region_loads_and_runs_without_code_changes` in `crates/sim/tests/content.rs`, proving a brand-new 4th Region `.ron` (`04_alabaster_citadel.ron`) loads, validates, generates, populates, and steps cleanly with zero code changes.
  - Verified radial stick deadzone (`0.15`) and aim-assist cone (`10°`, `0.5` strength, alive `Breakable` line-of-sight only) in `crates/sim/src/aim.rs` and `src/input/mod.rs`.
- **Documentation:**
  - Added `CONTENT_GUIDE.md` documenting every `.ron` schema, universal tag, registered `behavior_id`, parameter range, and validation command.
- **Verification gate:**
  - `cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (**130 passed**: 22 bin + 22 sim unit + 5 adversarial + 3 content + 21 gameplay + 5 phase5 + 16 robustness + 36 verbs), and `cargo run -- --smoke-test` all passed with zero warnings.

Open to verify during playtest:
- Playtest pass #1 completed (2026-12-19). Addressed all feedback:
  - **Lower, readable exit gates ([src/archways.rs](src/archways.rs)):** compacted from 3.85 m to 1.98 m high and stepped 0.55 m inside the north wall line with glowing lintel inlays, ground threshold runners, upward directional chevrons (`^`), and lower hovering reward orbs (`y = 1.05`) with brass halos (dimmed preview while locked, blazing emissive when open).
  - **Larger tactical rooms ([assets/content/shapes/](assets/content/shapes/), [worldgen.rs](crates/sim/src/worldgen.rs), [practice.rs](crates/sim/src/practice.rs)):** expanded all 4 playable shapes (~44 × 29 m floor area) with angled ricochet cover walls and fluted cover pillars; raised worldgen to 2–3 stamps, 2–4 extra exploitable hazards, and 3–7 enemy squads spread across the larger arenas.
  - **Smarter enemy AI & pathfinding ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [wardens.rs](crates/sim/src/behaviors/wardens.rs)):** added 9-ray obstacle-aware feeler steering (`navigate`) with persistent wrap side bias and ally separation around walls, pillars, and chasms; `ShieldCrab` leads skate velocity, `PebbleBot` spreads into pincer arcs, `BellDrone` orbits tactically at mid-range, `BastionCrab` stalks around cover, and `PrismWeaver` strafes around pillars. Leg-steering yields to hard knockbacks so enemies still fly cleanly off cliffs.
  - **Difficulty tuning ([assets/content/enemies/](assets/content/enemies/)):** faster `Stone Sentinel` cadence (`cooldown 1.55 s`, `shot_speed 12.2`, `telegraph 0.90 s`), faster `Shield-Crab` (`speed 4.1`, `turn 105°/s`, `armor_half_deg 72°`, kept at `health 2.0` so boulders one-shot crush), faster/larger `Pebble-Bot` packs (`speed 3.8`, `cluster 5`), and livelier `Bell-Drone` (`drift 4.2`).
  - **Score & combo system ([game.rs](crates/sim/src/game.rs), [persistence/mod.rs](src/persistence/mod.rs), [session.rs](src/session.rs), [ui/mod.rs](src/ui/mod.rs)):** added `score`, `combo` (`×1..×12`, `4.0 s` decay window, resets on `PlayerHit`), `best_combo`, `best_score`, multi-kill skewer bonuses, and no-hit room-clear bonuses persisted in `RunSave`. Added a minimal top-right score counter + depleting combo bar (hidden while paused) and expanded the Pause footer.
  - Verified with full gate (`cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` **133 passed**, `cargo run -- --smoke-test`) and windowed `--demo --screenshot` (`phase6_playtest_pass.png`).
- Playtest pass #2 completed (2026-12-19). Addressed layout clarity, readability, edition shaders, and room transitions:
  - **Simplified architectural layouts ([assets/content/shapes/](assets/content/shapes/), [worldgen.rs](crates/sim/src/worldgen.rs)):** pared all 4 expanded shapes down to clean symmetrical sanctuaries with an unobstructed center sightline; reduced worldgen to 1 centerpiece stamp (2 on Risk), 1–2 outer-lane hazards, and 2–5 high-threat squads with wider spacing margins.
  - **Balatro-style edition shaders ([src/shading/edition.wesl](src/shading/edition.wesl), [src/shading/mod.rs](src/shading/mod.rs)):** added `ExtendedMaterial<StandardMaterial, Edition>` (`Foil`, `Holographic`, `Polychrome`, `Negative`) with smooth zero-flicker Fresnel & diagonal spectral sheen. Wired to player shells (boosting intensity on next-to-fire, Holographic on recall, golden Polychrome when supercharged), exit gate reward orbs, Prism Mirrors (`Holographic` pane), and Sanctum Warden outer ground auras (`Polychrome`).
  - **Enemy vs. neutral readability & affordances ([src/entities/mod.rs](src/entities/mod.rs)):** added pulsing glowing crimson ground threat rings beneath every living enemy & warden (never on neutral props), plus diegetic affordance decals on neutral hazards (amber blast-radius hint ring on crystals, holographic pane & cyan bar on mirrors, neutral silver-cyan tool ring on boulders, glowing turquoise inner core on thermal vents, gold slab drop-zone ring on rope traps, muted ring on practice dummies).
  - **Hades-style chamber transitions ([src/session.rs](src/session.rs), [src/ui/mod.rs](src/ui/mod.rs)):** 3-phase transition (`0.28 s` exit glide + gold-trimmed dark-slate diagonal curtain sweep, seamless room swap, `0.36 s` reveal glide through the south archway) plus a minimal fading biome/chamber banner (`"SUNKEN JADE OASIS · CHAMBER N"` / `"SANCTUM WARDEN"`).
  - Verified with full gate (`cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` **133 passed**, `cargo run -- --smoke-test`) and windowed `--demo --screenshot` (`phase6_clarity_editions.png`).
- Playtest pass #3 completed (2026-12-19). Addressed bullet density, difficulty, expanded shaders, warping VFX, and larger labyrinth rooms:
  - **Carved architectural stone shader ([src/shading/stone.wesl](src/shading/stone.wesl)):** `StoneMat` (`ExtendedMaterial<StandardMaterial, Stone>`) adds world-space triplanar running-bond ashlar masonry courses, subtle mortar joints, mineral grain, cool ground-level weathering, and warm sunlit limestone lift across arena walls, pillars, and base plinths.
  - **Domain-warped animated VFX shader ([src/shading/fx.wesl](src/shading/fx.wesl)):** replaces plain circles and flat portals with animated geometric runes & vortices — rotating double-chevron crimson reticles with cardinal spikes (`EnemyRune`), heat-warped molten amber blast star runes (`BlastRune`), *Hades*-style swirling astral gate curtains (`PortalVeil`), twisted turquoise plasma vent spirals (`ThermalSpiral`), and warped expanding shockwave bursts (`ShockwaveBurst`).
  - **True screen-space optical warping ([src/shading/post.wesl](src/shading/post.wesl), [src/vfx/juice.rs](src/vfx/juice.rs)):** added up to 6 simultaneous UV distortion pulses (`Film::warps`) with chromatic refraction split — expanding shockwave ripples on blasts, smashes, Perfect Catches, dashes, multi-kills, and room clears, plus continuous inward gravitational lensing around active sitting Vortex shells.
  - **Expanded Edition shaders ([src/style.rs](src/style.rs), [src/entities/mod.rs](src/entities/mod.rs)):** applied `EditionMat` to enemy bullets (`Holographic` crimson-magenta), neutral amber crystals (`Polychrome`), obsidian boulders (`Foil`), Prism Mirrors (`Holographic`), Warden outer auras (`Polychrome`), shells, and exit gate reward orbs.
  - **Larger labyrinth rooms ([assets/content/shapes/](assets/content/shapes/), [tuning.rs](crates/sim/src/tuning.rs)):** expanded all 4 existing shapes to ~`50 × 34 m` interconnected corridors/baffles and added a 5th temple labyrinth shape, `cloister_maze.ron` (registered across all 3 regions). Updated `mote` wrap bounds in [particles.rs](src/vfx/particles.rs) and widened `worldgen` spawn zones.
  - **More bullets & higher difficulty ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [wardens.rs](crates/sim/src/behaviors/wardens.rs), [assets/content/enemies/](assets/content/enemies/), [world.rs](crates/sim/src/world.rs)):**
    - `Stone Sentinel` fires 3-bolt fans (`cooldown 1.05 s`, `shot_speed 12.8`, `telegraph 0.85 s`).
    - `Bell-Drone` emits periodic telegraphed 5-orb radial chime bursts (`drift 4.6`).
    - `Bastion Crab` emits 8-orb radial shockwave rings between plates; `Prism Weaver` fires 5-bolt prismatic fans (`cooldown 1.45 s`).
    - `Shield-Crab` (`speed 4.5`, `turn 120°/s`, `armor_half_deg 75°`) and `Pebble-Bot` (`speed 4.1`, `cluster 6`) move briskly; upgraded `navigate` to 11 feelers (`FEELER_REACH 5.8 m`).
    - Prevented walking heavy foes from accidentally team-killing allies in `world.rs` while keeping high-speed knockback crushes intact.
  - Verified with full gate (`cargo fmt --check`, `cargo check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` **133 passed**, `cargo run -- --smoke-test` — **6 shapes and 10 pedestals simulated**) and windowed `--demo --screenshot` (`phase6_labyrinth_shaders.png`).
- Playtest pass #4 completed (2026-12-19). Offscreen scrolling rooms, ~60% larger labyrinths, typed walls, and interactive ground patches/traps:
  - **Tight player-following camera ([src/camera/mod.rs](src/camera/mod.rs)):** replaced full-arena fit with a bold follow camera (`FOLLOW_DISTANCE = 27.0 m`, aim look-ahead `2.3 m`, soft arena bounds clamp, gentle recall zoom-out to `1.16×`, camera-anchored `DistanceFog`). Also recentered `CloudSea` ([src/vfx/clouds.rs](src/vfx/clouds.rs)), wrapped motes around the player ([src/vfx/particles.rs](src/vfx/particles.rs)), culled offscreen `WarpPool` pulses ([src/vfx/juice.rs](src/vfx/juice.rs)), and lowered `PILLAR_HEIGHT` to `2.15 m`.
  - **Hybrid offscreen indicators ([src/vfx/indicators.rs](src/vfx/indicators.rs)):** diegetic floor compass diamonds orbiting the skater pointing to sitting/offscreen shells (color-matched + golden when supercharged, coral while recalling) + crisp zero-text screen-edge diamonds pointing to open exit gates (cyan/amber) and nearest offscreen enemies (crimson).
  - **Full-room chase & BFS flow-field pathfinding ([crates/sim/src/nav.rs](crates/sim/src/nav.rs), [enemies.rs](crates/sim/src/behaviors/enemies.rs)):** baked a `1.6 m` BFS flow field over `Arena` (auto-rebaked when cracked walls break) so full-room chasers route smoothly around wide U-shaped walls from across giant rooms while keeping local feeler avoidance & separation. Tightened `SENTINEL_RANGE` (`20.0 m`) and Bell-Drone burst range (`18.5 m`) for offscreen fairness; bumped `RECALL_FAILSAFE_SECS` to `5.5 s`.
  - **Rooms enlarged ~60% ([assets/content/shapes/](assets/content/shapes/), [tuning.rs](crates/sim/src/tuning.rs), [worldgen.rs](crates/sim/src/worldgen.rs)):** expanded all 5 shapes from ~`50 × 34 m` to ~`80 × 53 m` (`arena::MAX_RADIUS = 52.0`) with wider worldgen scatter and 2–3 stamps / 4–8 squads.
  - **4 wall types ([schema.rs](crates/sim/src/content/schema.rs), [arena.rs](crates/sim/src/arena.rs), [shell.rs](crates/sim/src/shell.rs), [world.rs](crates/sim/src/world.rs), [src/arena/mod.rs](src/arena/mod.rs)):** `Stone` (carved ashlar bounce wall), `Mirror` (`Holographic` crystal pane — boosts shell speed `1.22×`, zero bounce cost, turns enemy shots friendly), `Cracked` (amber-fissured masonry — shatters under shells/blasts/heavy boulders to open shortcuts mid-fight), and `Grate` (bronze portcullis lattice — blocks bodies while shells, shards, enemy shots, and sightlines pass straight through).
  - **4 ground patches/traps ([src/shading/patch.wesl](src/shading/patch.wesl), [arena.rs](crates/sim/src/arena.rs), [player.rs](crates/sim/src/player.rs), [src/arena/mod.rs](src/arena/mod.rs)):** `Ice` (low-friction slick glacial slab), `Tar` (viscous amber bog slowing walkers & skating unless dashing), `Boost` (scrolling chevron slipstream strip accelerating bodies & shells), and `Spike` (pressure-triggered bronze grate with `0.65 s` pulsing telegraph and rising physical brass spike cones).
  - Added 3 unit tests in `crates/sim/tests/phase5.rs` covering BFS U-trap routing, Mirror/Cracked/Grate walls, and Ice/Tar/Boost/Spike patches; updated `adversarial.rs` and `robustness.rs` to allow shells through `Grate` walls while still blocking bodies.
- Playtest pass #5 completed (2026-12-19). Tougher Sanctum Wardens, moving turrets, distinct enemy projectiles, minimal UI, live intro launch, and dramatic death flow:
  - **Tougher multi-phase Wardens ([wardens.rs](crates/sim/src/behaviors/wardens.rs), [assets/content/wardens/](assets/content/wardens/)):** `Bastion Crab` (HP `22.0`, faster plates, 12-orb rings → Phase 2 16-orb staggered rings + aimed trio), `Twin Pendulums` (HP `13.0` each, active 8-orb chime rings escalating to 10-orb rage bursts when its twin falls), `Prism Weaver` (HP `19.0`, 7-bolt fans → Phase 2 9-bolt fans + 8-orb defensive rings).
  - **Moving turrets ([enemies.rs](crates/sim/src/behaviors/enemies.rs)):** `Stone Sentinel` now slowly creeps closer when far (`> 14.5 m`), retreats when crowded (`< 8.0 m`), and drifts slightly sideways via `navigate()` between shots, locking still during the final `0.25 s` telegraph.
  - **Distinct enemy projectiles ([world.rs](crates/sim/src/world.rs), [src/entities/mod.rs](src/entities/mod.rs)):** added `ShotKind` (`Dart` elongated crimson-gold lance for Sentinels, `Chime` turquoise-gold diamond bell orb for Bell-Drones & Twin Pendulums, `Bastion` heavy copper-crimson rock slug for Bastion Crab, `Prism` spinning magenta-cyan shard needle for Prism Weaver) each with its own mesh & `EditionMat`.
  - **Minimal UI ([src/ui/mod.rs](src/ui/mod.rs), [src/vfx/indicators.rs](src/vfx/indicators.rs)):** slimmer `24 px` translucent score HUD with crisp `TextShadow` and razor-thin `2 px` combo bar, leaner `110 × 1 px` chamber banner rule, and sleeker `11–18 px` edge diamonds.
  - **Live intro launch ([src/session.rs](src/session.rs), [src/main.rs](src/main.rs), [src/camera/mod.rs](src/camera/mod.rs), [src/ui/mod.rs](src/ui/mod.rs)):** on normal boot (`RunPhase::Title`), the skater gracefully carves a warm-up figure-8 loop in the live sunlit courtyard under dark-slate `LIVE SHELLS` / `PRESS ANY KEY` typography; pressing any key/click/button launches them straight into play (`0.55 s` dash + camera pull-out).
  - **Dramatic death flow ([src/session.rs](src/session.rs), [src/vfx/juice.rs](src/vfx/juice.rs), [src/ui/mod.rs](src/ui/mod.rs)):** double crimson-violet shockwave burst + warp ripple + camera zoom punch + slate-crimson veil; no auto-restart — holds on `FALLEN` + score/best and waits for any key/click/button press after a `0.85 s` lockout delay.
- Playtest pass #6 completed (2026-12-19). Contrast boost, 3D Bastion Crab shields, enemy bounce-on-kill, higher FPS feel, Ember Charger enemy, room-clear trap deactivation, and minimal clip & health UI:
  - **Crisper visual contrast ([src/shading/post.wesl](src/shading/post.wesl), [src/style.rs](src/style.rs), [src/camera/mod.rs](src/camera/mod.rs), [src/arena/mod.rs](src/arena/mod.rs)):** tightened filmic S-curve contrast (`0.62`), raised selective vibrance (`0.36`), restrained milky upper-left sun wash (`0.11 → 0.045`), tightened Bloom (`intensity 0.14`, `threshold 1.22`), toned down ground travertine toward shadow (`0.15`), boosted directional sun (`16_500`) against cooler slate ambient (`240`), and deepened contact shadows (`0.68`).
  - **Solid 3D Bastion Crab shields ([wardens.rs](crates/sim/src/behaviors/wardens.rs), [entity.rs](crates/sim/src/entity.rs), [bastion_crab.ron](assets/content/wardens/bastion_crab.ron), [src/entities/mod.rs](src/entities/mod.rs)):** raised Bastion Crab to 5 rotating armor plates (`half_plate = step * 0.30`) exposed via `Body::shield_plates`, and replaced thin `Mark::Line` stubs with chunky curved 3D obsidian-slate slabs capped with brushed brass rails and glowing amber-crimson `Foil` barrier bands rotating in lockstep with collision math.
  - **Basic bullets bounce off killed enemies ([shell.rs](crates/sim/src/shell.rs)):** bouncy shells (`Tag::Bouncy`, including `kinetic_standard`) now ricochet off enemies (`body.foe`) even on a killing blow, while shattered props/jars and non-bouncy heavy slugs still fly straight through.
  - **Higher-FPS feel ([src/main.rs](src/main.rs), [src/camera/mod.rs](src/camera/mod.rs), [src/arena/mod.rs](src/arena/mod.rs), [src/vfx/ribbons.rs](src/vfx/ribbons.rs)):** switched window `present_mode` to `PresentMode::AutoNoVsync` (tear-free `Mailbox` / `Immediate` low-latency presentation), interpolated the follow camera target with `fixed.overstep_fraction()`, halved shadow map resolution (`4096 → 2048` across 2 tight cascades), and smoothed shell ribbon trails (`MAX_SAMPLES 30`, `SAMPLE_STEP 0.10`).
  - **New enemy: Ember Charger ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [ember_charger.ron](assets/content/enemies/ember_charger.ron), [models.rs](src/entities/models.rs), [registry.rs](crates/sim/src/registry.rs), [CONTENT_GUIDE.md](CONTENT_GUIDE.md)):** horned furnace ram construct (`Look::Charger`, `behavior_id: "charger_bomb"`) registered in all 3 regions; stalks around cover via `navigate()`, telegraphs with pullback crouch + aiming line + growing blast ring, rockets forward at `14.5 m/s`, and detonates immediately (`fuse: 0.0`, `hurts_player: true`) on impact, wall-slam, or timeout — or chains with enemies/cracked walls when shot.
  - **Traps deactivate on room clear ([arena.rs](crates/sim/src/arena.rs), [world.rs](crates/sim/src/world.rs), [hazards.rs](crates/sim/src/behaviors/hazards.rs), [patch.wesl](src/shading/patch.wesl), [src/entities/mod.rs](src/entities/mod.rs)):** on `Event::RoomCleared`, spike grates switch to `SpikePhase::Disabled` (cooled dark slate grate, spikes retracted), `Vent` geysers power down (`ThermalSpiral` dims), `RopeTrap` knots disarm, and leftover hostile projectiles & pending impacts clear.
  - **Minimal Bullet Clip & Health UI ([src/ui/mod.rs](src/ui/mod.rs)):** top-left 3-diamond health pips synced to `player.petals` (pulsing crimson when down to 1 petal) and bottom-center clip dock showing all 3–4 shells with the next-to-fire bullet enlarged (`36 × 36 px`, gold rim when supercharged) and its `.ron` display name right above it (or `RECALL` while empty). Hidden on Pause, `Title`, and `Dying`.
  - Added 4 unit tests in `crates/sim/tests/phase5.rs` (`basic_bullet_bounces_off_enemy_even_on_kill`, `ember_charger_winds_up_charges_and_explodes`, `traps_and_enemy_shots_deactivate_on_room_clear`, `bastion_crab_exposes_five_rotating_shield_plates`) and updated `score_and_combo_multiply_decay_and_reset_on_hit`.
- Playtest pass #7 completed (2026-12-19). Homing-missile Ember Charger, novel Prism Lancer laser enemy, and real-time day-night cycle:
  - **Homing-missile Ember Charger ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [ember_charger.ron](assets/content/enemies/ember_charger.ron)):** doubled rush speed (`14.5 → 28.0 m/s`), added capped-turn-rate homing guidance (`turn_deg_per_sec: 120.0`), tighter `0.50 s` wind-up telegraph, and `1.05 s` fuse so it curves menacingly toward a runner yet overshoots dramatically on a crisp perpendicular dash or pillar wrap.
  - **New enemy: Prism Lancer ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [world.rs](crates/sim/src/world.rs), [prism_lancer.ron](assets/content/enemies/prism_lancer.ron), [models.rs](src/entities/models.rs), [src/entities/mod.rs](src/entities/mod.rs), [registry.rs](crates/sim/src/registry.rs)):** fires sweeping (`44°/s`), multi-bounce ricocheting solar lasers (`bounces: 3`) that ignore `Grate` walls, **gain `+1` extra bounce & overcharge electric cyan-gold off `Mirror` walls / `Reflector` prisms**, **ignite `Tag::Explosive` props/enemies when hot**, and **truncate cleanly against any player shell** (park or recall shells to shield yourself!). Rendered via a pooled HDR 3D `LaserBeam` system. Registered across all 3 regions.
  - **Real-time Day-Night Cycle ([style.rs](src/style.rs), [arena/mod.rs](src/arena/mod.rs), [clouds.rs](src/vfx/clouds.rs)):** added `DayCycle` (`cycle_secs: 90.0`, starting at bright sunlit mid-morning `phase = 0.25`) gliding smoothly through Dawn → Noon → Golden Hour → Dusk → Moonlit Indigo Night. Orbits `DirectionalLight` azimuth & elevation so long shadows rotate across the courtyard, blends fog, cloud sea, ground tone, and ambient fill while keeping night twilight-crisp and interactive emissives glowing boldly.
  - Added 3 unit tests (`ember_charger_accelerates_like_a_fast_homing_missile_and_is_jukable`, `prism_lancer_laser_bounces_off_mirror_and_is_blocked_by_shell` in [phase5.rs](crates/sim/tests/phase5.rs) and `day_cycle_transitions_smoothly_between_noon_and_moonlit_night` in [style.rs](src/style.rs)).
- Playtest pass #8 completed (2026-12-19). Dodgeable non-ricocheting lasers & embedded Noto Display/Sans fonts:
  - **Calm straight Prism Lancer lasers ([enemies.rs](crates/sim/src/behaviors/enemies.rs), [prism_lancer.ron](assets/content/enemies/prism_lancer.ron)):** removed ricochets (`bounces: 0.0`, stops cleanly on first wall/pillar/mirror/shell), lowered sweep rotation sharply (`44.0 → 14.0°/s`), gentler starting offset (`-0.24 rad`), longer `1.05 s` telegraph, `1.10 s` fire, and `2.15 s` cooldown — keeping shell-blocking and explosive-ignition synergies. Updated test in [phase5.rs](crates/sim/tests/phase5.rs) (`prism_lancer_laser_does_not_ricochet_and_is_blocked_by_shell`).
  - **Upgraded typography & fixed missing glyphs ([assets/fonts/](assets/fonts/), [src/ui/mod.rs](src/ui/mod.rs)):** embedded OFL `NotoSerifDisplay-Medium.ttf` (for `LIVE SHELLS`, chamber banners, `FALLEN`, `PAUSED`, and score) and `NotoSans-Medium.ttf` (for combo multiplier, prompts, clip names, and Pause menu) via `include_bytes!` + `Font::from_bytes`. Fixes the missing-glyph boxes for `·` and `×` that occurred with Bevy's built-in `FiraMono-subset`.
- Playtest pass #9 completed (2026-12-19). Volumetric 3D gacha laser, dynamic day-night arena lights, bullet point lights, and wider Bastion Crab shield gaps:
  - **3D gacha-style volumetric laser ([src/shading/laser.wesl](src/shading/laser.wesl), [src/shading/mod.rs](src/shading/mod.rs), [src/entities/mod.rs](src/entities/mod.rs)):** replaced the flat rectangular `LaserBeam` cuboid with a pooled multi-layer `LaserRig` powered by additive `LaserMat` — blazing white-hot inner core cylinder, Fresnel plasma sheath cylinder with axial energy streaks, counter-rotating double-helix energy ribbons, flared open-ended muzzle blast cone, spinning double-sided magic aperture sigil + framing energy ring, glowing impact flare orb + ground star/shockwave decal, volumetric chevron telegraph cylinder, and dynamic muzzle/impact `PointLight`s.
  - **Dynamic day-night arena lights ([src/style.rs](src/style.rs), [src/arena/mod.rs](src/arena/mod.rs), [src/archways.rs](src/archways.rs)):** added `DayCycle::lantern_factor()` and dynamic `style.lantern_ember` core material (cool amber glass by day, blazing orange-gold at dusk/night). Every pillar finial, corner obelisk brazier, colonnade hanging lantern, rim-wall sconce (spaced every 4 blocks along non-near walls), and exit archway gate now carries a staggered, softly flickering `PointLight` that automatically toggles on at dusk/night and off at morning/noon. Tuned moonlit night directional illuminance (`5_700 → 3_400`) so warm golden light pools pop vividly.
  - **Bullets emit dynamic light ([src/shells/mod.rs](src/shells/mod.rs), [src/entities/mod.rs](src/entities/mod.rs)):** every player shell carries a live color-matched `PointLight` (gold when supercharged, coral when recalling, brighter in flight and at dusk/night); enemy projectiles, friendly reflected shots, and shards share a proximity-prioritized pool of 20 `ShotLight`s tinted by `ShotKind` (`Dart` crimson, `Chime` jade, `Bastion` copper, `Prism` magenta).
  - **More open Bastion Crab shields ([assets/content/wardens/bastion_crab.ron](assets/content/wardens/bastion_crab.ron), [crates/sim/src/behaviors/wardens.rs](crates/sim/src/behaviors/wardens.rs), [src/entities/mod.rs](src/entities/mod.rs)):** lowered plates `5 → 3`, narrowed `half_plate` `0.30 → 0.17` (~`34%` covered vs `~66%` open, down from `60%` covered), slowed rotation `48 → 36°/s`, and trimmed rendered slab overhang (`1.08 → 1.0`) so visual edges match collision arcs tightly. Updated test in [phase5.rs](crates/sim/tests/phase5.rs) (`bastion_crab_exposes_three_wide_gapped_shield_plates`).
  - Added `lanterns_stagger_on_during_dusk_transition` in [src/style.rs](src/style.rs) and verified zero warnings across `fmt`, `clippy`, `test` (**144 passed**), `--smoke-test`, and windowed `--demo --screenshot`.
- Playtest pass #10 completed (2026-12-19). Top-center combo meter, room-clear indicator & haste, heal flair, and UI-safe directional enemy markers:
  - **Top-center combo meter ([src/ui/mod.rs](src/ui/mod.rs)):** split `ComboHud` out of `ScoreHud` into its own top-center display (`22 px` serif `×N`, `118 × 3 px` bar with dark track & shadow) and nudged `ChamberBanner` down to `top: 88 px` so they never collide.
  - **Room-cleared indicator & extra movespeed ([crates/sim/src/player.rs](crates/sim/src/player.rs), [crates/sim/src/game.rs](crates/sim/src/game.rs), [src/session.rs](src/session.rs), [src/ui/mod.rs](src/ui/mod.rs), [src/player/mod.rs](src/player/mod.rs)):** added `cleared_haste` (`1.35×` max skate speed & `1.25×` accel while `world.cleared`), subtle turquoise-gold floor wind ring around the skater, celebratory `"CHAMBER CLEARED"` / `"GATES OPEN · +SPEED"` banner on clear, and a persistent pulsing `"CLEARED"` badge under the score HUD.
  - **Heal flair ([src/vfx/juice.rs](src/vfx/juice.rs), [src/vfx/particles.rs](src/vfx/particles.rs), [src/player/mod.rs](src/player/mod.rs), [src/ui/mod.rs](src/ui/mod.rs)):** on `Event::PetalRegrown`, triggers a gentle screen-space warp ripple, double emerald-gold `ShockwaveBurst` decals, 18 rising mint-gold sparkles + floor rings, outward shield petal spin/scale-pop, and a golden-mint scale-pop flash on the regrown `HealthHud` diamond pip.
  - **UI-safe directional enemy markers ([src/vfx/indicators.rs](src/vfx/indicators.rs)):** scaled markers up when `<= 3` enemies remain (`1.35×` at 3, `1.65×` at 2, `2.05×` with golden border & outer alert halo at 1). Added `ui_exclusion_rects` + `avoid_ui` so markers push cleanly clear of `HealthHud`, `ComboHud`, `ScoreHud`/`ClearedBadge`, and `ClipHud`. Added rotating high-contrast crimson chevron pointer arrows (`EdgePipArrow`) + dark slate borders so direction stays unmistakable even on bright sandstone or when inset away from screen edges.
  - Added tests: `player_gets_extra_movespeed_when_room_is_cleared` ([phase5.rs](crates/sim/tests/phase5.rs)), `scarcity_scale_enlarges_markers_for_last_three_enemies` & `avoid_ui_pushes_markers_clear_of_hud_rects` ([indicators.rs](src/vfx/indicators.rs)). Verified zero warnings (**147 passed**).
- Playtest pass #11 (2026-12-19). Centred clip dock, clip progression and a difficulty ramp:
  - **Centred clip dock ([src/ui/mod.rs](src/ui/mod.rs)):** unused slots were only hidden, so they still took up space and pushed the row left. They now leave the layout. Checked with 1 and 7 shells in headless `gamescope` screenshots.
  - **Clip progression ([progression.rs](crates/sim/src/progression.rs), [session.rs](src/session.rs)):** 1 shell in chamber 1, one more every 2 clearings, 7 from chamber 13. A shell reward fills the new slot when there is one and otherwise replaces the oldest. Saves take their clip size from depth.
  - **Difficulty ramp over the same 12 clearings:** squads = shells + 1 (+1 on Risk), herds grow from half to full size, enemy reload tempo goes from `0.6×` to `1.15×` (telegraphs unchanged), and enemies unlock by `min_depth`: Pebble-Bot and Sentinel 0, Bell-Drone 1, Shield-Crab 2, Ember Charger 4, Prism Lancer 6.
  - **Gentle first room:** a run now opens on a generated depth-0 clearing, not the practice layout with everything in it.
  - Full gate passed (**152 tests**). Not playtested: the ramp's numbers are a first guess.
- Playtest pass #12 (2026-12-19). Door offers ([worldgen.rs](crates/sim/src/worldgen.rs), [session.rs](src/session.rs)):
  - The doors of a room never offer the same thing twice while the region's pool can fill them.
  - Shells never equipped in the run come first, then ones not in the clip, then the rest; region weights apply within each group. Warden doors likewise lead with mods not yet fitted.
  - The save records what has been equipped (`equipped=`); older saves start from the current clip. Restart and death clear it.
  - Full gate passed (**155 tests**). Not playtested.
- Playtest pass #13 (2026-12-19). Less repetitive doors:
  - **A new seed per run ([session.rs](src/session.rs)):** first launch, death and Restart Run each draw one; a resumed save keeps its own. `--demo` keeps the old fixed seed so screenshots compare. A one-off sweep of 14,400 generated rooms found none empty, short of doors or with a walled-off ground enemy.
  - **Orb colours:** Heavy Slug is now deep blue (was close to Vortex's violet), Curved Recall violet (was close to Superheated's orange), and kinetic keeps its turquoise behind amber Risk doors. Checked in headless screenshots of all ten orbs.
  - Full gate passed (**156 tests**). Not playtested.
- Playtest pass #14 (2026-12-19). Spec gaps found by checking the code against it:
  - **Doors show what they give ([src/pedestals.rs](src/pedestals.rs)):** the spec's self-demonstrating pedestals only ever ran in the F1 room, and doors showed a coloured orb. Each open door now hangs a small stage above its lintel running that item's `demo_behavior` in the real sim, in the item's colour, with a turquoise or amber (Risk) rim. Demos pause with the game.
  - **Taking a popped shell back undoes the swap:** it used to overwrite the next slot along. Its model is also rebuilt when the next clearing pops another, and no longer jitters.
  - **A resumed Risk clearing stays a Risk clearing:** saves now record `risky` and `next_replace`.
  - Full gate passed (**158 tests**). Checked in headless screenshots, not playtested.
- Not done from the spec: shooting a door's pedestal does not equip its item (only skating through does).
- Ready for follow-up playtest: check top-center combo placement, room-clear haste feel, heal burst flair, offscreen enemy marker clarity, the difficulty ramp, and whether the door stages read at couch distance.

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
- An orbiting clip of 1 to 7 shells: ricochets, settling, recall with preview rays, Perfect Catch.
- Swept collision against outlines (concave too), angled walls, pillars and bodies.
- Tags and verbs: every hazard and enemy is a body that reacts only to its tags, so any shell
  works on any of them.
- Seven shells, three frame mods (practice room only), six hazards and four enemies, all defined in `.ron` files and
  checked on startup. A new file that reuses a behaviour needs no code.
- Generated rooms joined by exit doors, each with a purpose, breakable clutter and doors that
  demonstrate what they give; shield petals, three Wardens, a difficulty ramp, score and combo,
  auto-save and resume.
- A follow camera, procedural audio, a controller-navigable pause menu with video options,
  Pixel Mode and 8-Bit Mode.
- A practice clearing with every hazard and enemy, which refills 3 s after the foes are gone
  (now only reached by leaving the F1 room).
- The F1 practice room: spawn anything, load any shell, fit any mod, watch each item's
  pedestal demonstration, switch region and adjust tuning.

## Running

```sh
cargo run                               # borderless fullscreen
cargo run -- --windowed --sandbox       # start in the practice room
cargo run -- --smoke-test               # parse content and simulate play, no window
cargo run -- --demo --screenshot /tmp/frame.png   # scripted player, save a frame, exit
cargo run -- --exit-after 5             # close after N seconds
cargo test
FUZZ_RUNS=600 cargo test -p sim --test robustness   # ten times the usual random play
TARGET_DIR=/mnt/diskct/cargo-target/live-shells packaging/package.sh linux-x86_64   # pack into dist/
```

To stage a screenshot, add to `--demo`: `--at SECS` (when to take it, at least 2 s), `--region N`,
`--depth N`, `--room ID`, `--overview` (the whole room from above), `--title`, `--cleared` (doors
open), `--near exit|foe|x,y` (stand still there), `--pixel`, `--retro` (8-Bit Mode) and
`--menu main|video` (pause there). `--hour 0..1` freezes the day cycle there, and `--size WxH`
sets the window. A demo ignores saved video settings, but a connected controller still reaches it.

`--bench SECS` times every frame after a 4 s warm-up (or `--at`), prints the percentiles, the
worst frames and the GPU time of each pass, and exits. To run it without a window on the desktop:

```sh
gamescope --backend headless -r 1000 -W 2560 -H 1440 -w 2560 -h 1440 -- \
  env -u WAYLAND_DISPLAY <binary> --windowed --demo --size 2560x1440 --bench 10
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
  - `worldgen.rs` picks and fills a room; `layout.rs` mirrors it and fills its plots; `props.rs`
    is the breaking of clutter. `examples/roommap.rs` draws rooms as SVG.
- `src/`: turns devices into `sim::game::Input`, steps the sim at 120 Hz and draws it.
  `entities/` draws bodies; `arena/` draws the room (`furniture.rs` clutter, `landmarks.rs`
  pillars, walls and paving); `sandbox/` is the practice room.
- `assets/content/`: regions, shapes, stamps, shells, mods, hazards, enemies and wardens.

## Decisions that refine the spec

Agreed with the owner:

- Holding recall shows the preview rays; releasing recalls. A quick tap still feels immediate.
- 14–18 m is a clearing's half-width; half-depth stays at 13 m or less so it fits the locked
  camera. The default window is borderless fullscreen.
- Shapes for new things are modelled from image references.
- The clip starts at 1 shell, gains 1 every 2 clearings and caps at 7 (replaces the spec's
  "start with 3, cap at 4"). Difficulty starts gentler and climbs with it.
- Curved Recall is a shell, not the spec's frame mod, and the Tether works from any slot.
- A replaced shell is simply gone; the spec drops it behind the skater to be taken back.
- Doors offer only shells, after a Warden too; the spec has Wardens offer a frame mod. The
  three mods are still in the content and the practice room, but a run cannot get one.

Chosen with the new rooms, open to change:

- The spec's example shapes (`canyon_bend`, `twin_islands`, `pillar_ring`) are gone, replaced by
  rooms with a purpose.
- Clutter is decoration only: no score, no drops, no cover.

Chosen during the visual overhaul, open to change:

- The matte faceted look replaces section 3's glossy enamel and brass, its textured floor details
  (grain, rippled sand, caustics) and its region colours. The colours live in the region files.
- The title screen lists the controls. The HUD stays as health, score and clip.

Chosen during Phase 1, open to change:

- Recall passes over walls and pillars, so it can never trap a shell.
- Recall is not buffered, unlike fire and dash: a deferred recall would swallow a shot as soon
  as the 0.18 s lockout ended.
- The leftmost shell in hand fires next, so every recall starts the clip over from the left.
  A rotating order started mid-row after a recall and the mark jumped as shells landed. The
  mark is on the shell a shot would fire, and on the leftmost one in the air when none is in
  hand.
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

- Shooting a door's pedestal does not equip its item. The spec allows it "while passing", but a
  stray ricochet in a cleared room would then pick a door by accident.
- The owner wants to keep upgrades, but since they left the doors a run cannot get one. How one
  should be offered without reading as a second Kinetic is open.
- Doors can still offer plain Kinetic later in a run, where it replaces the oldest shell, which
  may be a better one.
- Room changes use a curtain sweep, not the spec's stitched passages.
- `SPEC.md` still describes older looks: section 3 the glossy detail, section 8 a toon shader
  and outlines.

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
