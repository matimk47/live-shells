# Live Shells & Recall

A relaxed, endless top-down shooter for the couch, built in Rust with Bevy. You fire a small
clip of ricocheting shells and magnetically pull them back through whatever is in the way.

Early development: a sunlit architectural practice clearing with every shell, mod, hazard and enemy to try, rendered with procedural PBR shaders, ribbons, particles, hitstop, shake and an optional 640×360 Pixel Mode. See [PROGRESS.md](PROGRESS.md) for what works and [SPEC.md](SPEC.md) for the design.

## Run

Needs Rust 1.97.1 or newer and Linux (Wayland or X11) with Vulkan.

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
