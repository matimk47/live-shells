# Live Shells & Recall

A relaxed, endless top-down shooter for the couch, built in Rust with Bevy. You fire a small
clip of ricocheting shells and magnetically pull them back through whatever is in the way.

Early development: a sunlit architectural practice clearing with every shell, mod, hazard and enemy to try, rendered with procedural PBR shaders, ribbons, particles, hitstop, shake and optional Pixel and 8-bit modes. See [PROGRESS.md](PROGRESS.md) for what works and [SPEC.md](SPEC.md) for the design.

## Download

Builds for Windows, macOS and Linux are on the [releases page](https://github.com/matimk47/live-shells/releases). They are not code-signed, so the release notes say how to get past the first-run warning.

## Run from source

Needs Rust 1.97.1 or newer. On Linux it also needs Vulkan, Wayland or X11, and the ALSA and udev development packages.

```sh
cargo run                  # borderless fullscreen
cargo run -- --windowed    # in a window
```

## Controls

| Action | Gamepad | Keyboard and mouse |
|---|---|---|
| Skate | Left stick | WASD |
| Aim | Right stick | Mouse |
| Fire | RT | Left click |
| Recall (hold to preview, release to pull) | LT | Right click |
| Dash, and Perfect Catch tap | A | Space |
| Pause (then Y / P for Pixel Mode, View / Q to quit) | Start | Esc |
| Practice room | View | F1 |

A dash follows the stick or your drift, so tapping A while standing still only times a catch.

### Practice room

The menu and readout are in the bottom left corner.

| Action | Gamepad | Keyboard |
|---|---|---|
| Pick a row | D-pad up and down | Up and down arrows |
| Change its value | D-pad left and right | Left and right arrows |
| Spawn, load a shell, fit a mod | LB | T or Enter |
| Clear the room | X | C |
| Change clip size | Y | K |
| Next or previous region | RB, L3 | ], [ |
| Reload the room | R3 | R |

To see every shell and mod demonstrate itself, set the pedestals row to All.

## Test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- --smoke-test  # simulates play without opening a window
```

## Release

Set the version in `Cargo.toml`. `packaging/build-local.sh` builds and packs the Linux and Windows releases on a Linux machine (it needs Docker, cargo-xwin, Wine and 7z); upload them with `gh release upload`. macOS needs Apple's SDK, so it is built by GitHub Actions, which only runs when started by hand: `gh workflow run release.yml --ref main` builds all three platforms without releasing, and you take the macOS file from that run. Started on a `v*` tag instead, it also leaves a new draft release.
