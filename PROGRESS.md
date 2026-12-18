# Progress

| Phase | Status |
|---|---|
| 0: Bootstrap and audit | Done (2026-12-18) |
| 1: Core graybox and physics tests | Not started |
| 2–6 | Not started |

## What works

- A window opens with a graybox of `wide_basin` in the Region 1 palette, one shadowed sun and the spec camera.
- Verified on native Wayland and on X11 (`env -u WAYLAND_DISPLAY`), Vulkan on the RTX 4070 SUPER.
- `.ron` files in every content category parse; errors name the file.
- `cargo check`, `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` are clean.

## Running

```sh
cargo run                                  # the game
cargo run -- --smoke-test                  # parse content, no window (simulation steps come in Phase 1)
cargo run -- --screenshot /tmp/frame.png   # save one frame and exit
cargo run -- --exit-after 5                # close after N seconds
cargo test                                 # includes the sim crate
```

## Host audit

- Artix Linux (dinit), Hyprland on Wayland with XWayland.
- rustc 1.100.1; Bevy 0.20.1 (needs 1.97.1 or newer). Verify APIs against
  `~/.cargo/registry/src/*/bevy*-0.20.1`; do not rely on memory of older Bevy.
- Also resolved: wgpu 30, winit 0.30, gilrs 0.11, rodio 0.22, glam 0.33, ron 0.12.
- Audio: PipeWire; the default output opened without warnings.
- Gamepad: **none detected** (see open items).

## Build storage (this machine)

The root disk was 98% full, so build output goes to a 25 GB ext4 image:

- Image: `/mnt/diskct/cargo-target/live-shells.img` (sparse, grows as used)
- Mounted at: `/mnt/diskct/cargo-target/live-shells` through a line in `/etc/fstab`
  (backup at `/etc/fstab.bak-live-shells`)
- Selected by `.cargo/config.toml` (git-ignored)
- The empty mount point is read-only, so builds fail if the image is not mounted.

Usage after Phase 0 build, test and clippy: 2.9 GB. When full, run `cargo clean`.
To grow it: unmount, `truncate -s 40G`, `e2fsck -f`, `resize2fs` on the image, mount.

## Layout

- `crates/sim`: window-free logic (tuning constants, content schema; collision, shell state
  and world generation are stubs). It must not depend on Bevy.
- `src/`: the Bevy game. Most modules are stubs labelled with their phase.
- `assets/content/`: one example per category. References are not validated until Phase 2.

## Assumptions made

- `sim` is a separate crate so the compiler enforces the "testable without a window" rule.
  Add `glam = "0.33"` there in Phase 1.
- Wayland and X11 are both enabled (Bevy 0.20 default).
- Content is read from `assets/` beside the executable, else from the source tree. The
  executable now lives on the build image, so the fallback matters when launching it directly.
- Phase 3 shaders should be embedded in the binary, for the same reason.

## Open items before or during Phase 1

1. **The locked camera cannot frame the locked arena sizes.** At 54° pitch, 36° FOV and 34 m,
   the screen shows about 29 m of ground depth (17.9 m beyond the look-at point, 11.0 m in
   front), or 35 m at 1.2× zoom. A clearing of radius 14–18 m is 28–36 m deep. Proposed: treat
   14–18 m as half-width, cap half-depth at 13 m, and aim about 3.4 m towards the viewer to
   centre the frame.
2. **Window shape.** A tiled, near-square window crops the arena's sides. Proposed: fit the
   camera to the aspect ratio and default to borderless fullscreen.
3. **Recall input.** The spec has LT recall shells and also show preview lines while held.
   Proposed: press shows the preview, release recalls. Needs the owner's confirmation.
4. **"Cleanly aligned skate pass"** (Perfect Catch) is undefined. Proposed: moving towards the
   returning shell above a speed threshold. A missed dash tap should also have a short lockout,
   so mashing cannot win the catch.
5. **Controller.** The game saw no gamepad with a Steam Controller Puck plugged in and Steam
   running (the controller may have been off). Without a virtual pad from Steam Input it can
   appear as keyboard and mouse only. Check with the controller on, directly and as a
   non-Steam game.
