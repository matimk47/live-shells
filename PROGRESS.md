# Progress

The current state only. Read the section you need. Past work is in [HISTORY.md](HISTORY.md) and the code map is in [AGENTS.md](AGENTS.md).

| Phase | Status |
|---|---|
| 0: Bootstrap and audit | Done (2026-12-18) |
| 1: Core graybox and physics tests | Done (2026-12-18); owner playtested: "works well" |
| 2: Content registry and core verbs | Done (2026-12-18); owner playtested: "fine" |
| 3: Art, shaders and juice | Done (2026-12-18); owner approved ("Its fine so lets continue") |
| 4: Procedural audio | Done (2026-12-18); owner approved ("These are good") |
| 5: Seamless world stitching, wardens and persistence | Done (2026-12-19); owner approved ("Continue to the next phase") |
| 6: Pause menu, polish and verification | Done (2026-12-19); owner approved ("Yeah it feels fine") |

## What works

- The courtyard compass points north to the Endless door. Its gates share the chamber exits’ stone arch, stretched taller in the hub to frame the floating gems.
- Variable-height courses share subdued joints. The floor shader draws up to 64 strip or ring inlays per room. The hub compass replaces the default floor medallion.
- A gold sunburst round a shell's seal, in the clip or loadout, marks a perfect catch. It is a change of shape because some shells are yellow anyway.
- The courtyard Profile Mirror previews headwear, shoulders and skates. Hold Q/E or LB/RB to rotate. Each slot shows progress toward its locked styles.
- The mirror animates the skater on real time while gameplay stays paused. Outfit changes leave courtyard doors intact.
- Defeated enemies tumble briefly after the hit. The animation pauses with play and clears on room changes.
- Hover-skate movement, dash, aim with gentle assist; gamepad and keyboard/mouse.
- An orbiting clip of 1 to 7 shells: ricochets, settling, recall with preview rays, Perfect Catch.
- Swept collision against outlines (concave too), angled walls, pillars and bodies.
- Tags and verbs: every hazard and enemy is a body that reacts only to its tags, so any shell
  works on any of them.
- Seven shells, three frame mods (practice room only), six hazards and eight enemies, all defined in `.ron` files and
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

- From [DESIGN_V2.md](DESIGN_V2.md): the courtyard hub and its doors, the Practice Hall, run
  modes and Challenge Seals, the loadout screen, trick pop-ups, achievements, profiles and
  leaderboards (the worker is in `backend/`).
- Pause → Stats shows per-profile Lifetime totals and Personal bests alongside a Current run snapshot.
  Older totals and earned unlocks carry forward. New counters start when tracking begins.
- Each mode has one board, challenge runs included. A player has at most three lines on it,
  under their current name. Names are unique.
- On Wayland the screen stays awake while the game window is up (`src/wake.rs`).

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
packaging/build-local.sh                # release builds for Linux and Windows, without CI
```

To stage a screenshot, add to `--demo`: `--at SECS` (when to take it, at least 2 s), `--region N`,
`--depth N`, `--room ID`, `--overview` (the whole room from above), `--title`, `--cleared` (doors
open), `--near exit|foe|x,y` (stand still there), `--pixel`, `--retro` (8-Bit Mode) and
`--menu main|video|mirror` (pause there), `--all-shells` (carry one of each), `--charged` (every
other one perfect-caught) `--loadout`,
`--fallen` (the defeat screen),
`--lineup enemies|wardens` (one of each round the skater; add `--title` to hold them still),
`--film N` (saves N frames in a row from `--at`, as `NAME.000.png` on, to judge motion) and `--outfit HEAD,SHOULDERS,SKATES` (names from the mirror; `,,` for the original look). `--hour 0..1` freezes the day cycle there, and `--size WxH`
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

## Decisions that refine the spec

Agreed with the owner:

- Holding recall shows the preview rays; releasing recalls. A quick tap still feels immediate.
- 14–18 m is a clearing's half-width; half-depth stays at 13 m or less so it fits the locked
  camera. The default window is borderless fullscreen.
- Shapes for new things are modelled from image references.
- The default Endless clip starts at 2 shells, gains the third at depth 6 and the fourth at
  depth 11 (`DESIGN_V2.md` section 1, `progression.rs`). Difficulty starts gentle and climbs
  until depth 12.
- Curved Recall is a shell, not the spec's frame mod, and the Tether works from any slot.
- A replaced shell is simply gone; the spec drops it behind the skater to be taken back.
- Doors offer only shells, after a Warden too; the spec has Wardens offer a frame mod. The
  three mods are still in the content and the practice room, but a run cannot get one.

- Nine Challenges cycle through three tiers, adding 5 to 15% score (1 to 3 **Burden**) per tier.
  Each counts once for achievements. Basic Shells overrides No Swapping, which then contributes
  no score, Burden, or clear credit.
- A profile has a private random key; the leaderboard knows it by the key's hash. The board
  numbers a taken name, and the game adopts what it gives back.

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
- A "bounce" for Arc and Superheated means a wall or mirror, not a body.
- Prism throws two splinters off every wall, mirror and body hit in flight (none on recall).
  The shell itself flies on, so no ammo is ever split away.
- Heavy Slug does 1 damage with a mass of 6, so a crab survives the first hit and is sent
  flying. It gets through the crab's armour.
- Superheated Bounce adds a whole point of damage, enough to matter against 2 health.
- Enemy shots are stopped by anything solid on the floor, and pass under airborne drones.
  Moving shells, shards and the tether beam break them.
- Walkers steer round chasms; anything knocked hard enough still goes over.
- Both aim guides use the same dash length and spacing. When the next bank cannot be
  predicted, the short guide fades with distance.
- Enemies and Wardens share a matte ring in the warning colour. A thicker rim marks active contact damage.
- Every shot warning is traced with `sim/trace.rs`, the rule shots fly by. Hostile shots are
  ivory with a vermilion band; turned ones show two open arcs.
- Exits without a shell reward still animate their threshold, chevrons and veil on room clear.
- An enemy with `per_room` first appears alone among swarmers at its `min_depth`.
- A chasm is placed with a skater-wide lane between it and any wall.
- The Bell-Drone's "shield-charge" is 2 s of protection until shields exist in Phase 5.
- The practice clearing refills with nothing closer than 6 m to the skater.

Gotchas:

- The Practice Hall's grate is added by `Session::enter_hub`, not `hub.ron`, because a shape
  obstacle may not touch the outline.
- Achievements are tiers of ladders (`achievements::ladders`), one ladder to a stat. Saved ids never
  change; four that repeated another tier's goal were dropped on 2026-12-22.
- Achievements count only in live runs, never the courtyard, the practice room or a demo.
- `floor_bake.rs` bakes static floor albedo/normals offscreen into two `RenderTarget::Image`
  targets; wait for `PipelineCache::waiting_pipelines()` to drain and both `ground_bake.wesl`
  pipelines to be `Ok` before turning the bake cameras off, because `upscaling` returns early
  until `BlitPipeline` is ready.
- Keep `NoIndirectDrawing` and `ClusterConfig::FixedZ { total: 256, z_slices: 1 }` on the main
  3D camera; with ~200–400 welded meshes they cut draw-submission and lighting overhead sharply.

## Open items

- Parked by the owner on 2026-12-22, to be picked up again if new ideas come. They liked the "Roll & Reload" Shell Style best and want a separate new game built on it, without recall or bouncing shells. Both trial styles ("Up Close" and "Roll & Reload") stay in the menu here; Classic is the default.
- The owner disliked these in Enter the Gungeon, so avoid them: slow progression, a few overpowered guns, high difficulty, ammo that runs out and gets hoarded, a cap on damage to bosses (it makes builds pointless), two players barred from the same kind of main character, and too little focus on the gun and on using it.
  Runs in it stay off the leaderboards. The classic style is the default and is also kept as the tag
  `classic-shells`. The owner wants shooting, trick shots, dodging and timed inputs, not assists.
- Playtest the 2026-12-22 restyle: panels, shell seals, quieter rooms, the scholar's arms (checked frame by frame only)
  and the Shield-Crab's narrower guard (55° each side), also on a TV. Pixel and 8-Bit Mode were only
  checked in screenshots.
- [Combat roadmap](COMBAT_DESIGN.md) Plans 1 and 2 are implemented, and the owner has playtested
  them and is happy apart from the Heron (reworked 2026-12-22, to be played again).
- A Heron with no bank on offer prowls round the skater, then takes a straight shot with the same
  warning.
- Not built: the roadmap's crowd rule (stagger a third attack), only wanted if warnings overlap.
- `release.yml` now fails Windows builds if `game.log` reports shader/pipeline/DX12 errors or
  panics even when the slow WARP screenshot step times out. Because `release.yml` runs only on
  manual dispatch, verify with Wine + Microsoft's compiler before publishing:
  `winetricks d3dcompiler_47 vkd3d dxvk` in a spare `WINEPREFIX`,
  `WGPU_BACKEND=dx12 WGPU_DX12_COMPILER=fxc`, one run at a time, frame taken after 35 s.
- The Windows and macOS paths in `src/wake.rs` were added without compiling on those targets.
- Look at CI's macOS and Windows screenshots before publishing: the job passes whatever they show.
  macOS must not use `NoIndirectDrawing` (the floor vanishes).
- The Trinket Altar looks right in a screenshot; playtest swapping trinkets in a run.
- `slab.wesl` and `post.wesl` changed on 2026-12-22 and have not been through the Windows shader
  check above.

## Playtest notes

Not yet tried by hand (2026-12-20): hover, drag and drop and pad focus on the redrawn screens.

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
