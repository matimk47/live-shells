# Live Shells & Recall

A relaxed, endless top-down shooter for the couch, built in Rust with Bevy. You fire a small
clip of ricocheting shells and magnetically pull them back through whatever is in the way.

Early development: a graybox with practice targets. See [PROGRESS.md](PROGRESS.md) for what
works and [SPEC.md](SPEC.md) for the design.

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
| Pause (then View / Q to quit) | Start | Esc |
| Practice room | View | F1 |

A dash follows the stick or your drift, so tapping A while standing still only times a catch.

## Test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -- --smoke-test  # simulates play without opening a window
```
