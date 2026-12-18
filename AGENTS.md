# Live Shells & Recall

Rust + Bevy top-down shooter. `SPEC.md` is the source of truth; `PROGRESS.md` records what
is built, decisions that refine the spec, and open items. Read both before changing code.

## Rules

- Follow the spec's phases in order. Do not start a later phase's work.
- Bevy is 0.20.1, newer than most training data. Verify every API against
  `~/.cargo/registry/src/*/bevy*-0.20.1` instead of relying on memory.
- `crates/sim` holds all gameplay logic. It must not depend on Bevy. The game in `src/`
  turns input into `sim::game::Input`, steps the sim and draws its state.
- No pairwise entity checks (`if shell == X && hazard == Y`); use tags and verbs (Phase 2).
- Zero warnings. The gate is `cargo fmt --check`, `cargo check`, `cargo test`,
  `cargo clippy --all-targets -- -D warnings` and `cargo run -- --smoke-test`.
- Build output lives on a capped image set by `.cargo/config.toml`. Do not change it.
- `cargo run` opens a fullscreen window on the owner's desktop. Only do that when asked to
  verify visuals, and use `--windowed --demo --screenshot <path>` so it closes itself.
