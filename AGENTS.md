# Live Shells & Recall

Rust + Bevy top-down shooter. `crates/sim` is all the gameplay logic; `src/` turns input into
`sim::game::Input`, steps the sim at 120 Hz and draws its state.

## When asked for several things

If a message asks for two or more things (a list, a run of complaints, "also ..."), do this
before touching any code:

1. Write every ask into `TASKS.md` (git-ignored) as a numbered checklist, keeping the owner's
   wording and any detail needed to finish it. Show the owner the list.
2. Do one item at a time: read what it needs, change it, `cargo check`, tick it. Do not read
   files for later items yet.
3. If an item is unclear, ask about it and carry on with the others.
4. After a compaction or restart, read `TASKS.md` and `git status --short` first. Do not redo
   ticked items.
5. Run the gate, then report every item: done, not done (and why), or not checked by eye.

If `TASKS.md` already has unticked items from an earlier request, tell the owner and ask before
replacing them.

## Read only what the task needs

The docs and larger source files will fill your context if read whole.

- Do not read `SPEC.md`, `PROGRESS.md`, `HISTORY.md`, `DESIGN_V2.md` or `CONTENT_GUIDE.md`
  front to back. Run `grep -n '^##' FILE` and read only the section that bears on the task.
- Start from the map below, then search: `grep -rn 'name' src crates`.
- For a file over 300 lines, outline it and read only the ranges you need:
  `grep -nE '^ *(pub(\(crate\))? )?(fn|struct|enum|impl|mod) ' FILE`
- Never read `Cargo.lock`, `target/` or `.wrangler/`.
- Keep output short: `cargo check -q --message-format=short` (same flags for clippy) and
  `cargo test -q`. While working, test one area: `cargo test -q -p sim --test verbs`.

## Where things are

`sim/` below means `crates/sim/src/`.

| Task | Look in |
|---|---|
| Shell flight, catch, recall | `sim/`: `shell.rs`, `catch.rs`, `collision.rs`, `behaviors/shells.rs`, `hooks.rs` |
| Step order, score, events | `sim/game.rs` |
| Damage, verbs, tags, shots, blasts | `sim/`: `world.rs`, `entity.rs` |
| Enemies, Wardens, hazards, mods | `sim/behaviors/`, listed in `sim/registry.rs` |
| Movement, aim, pathfinding | `sim/`: `player.rs`, `aim.rs`, `nav.rs`, `arena.rs` |
| Rooms, difficulty, run modes | `sim/`: `worldgen.rs`, `layout.rs`, `progression.rs`, `modes.rs`, `practice.rs`, `props.rs`; `crates/sim/examples/roommap.rs` draws rooms as SVG |
| Numbers and content | `sim/tuning.rs`, `assets/content/*/*.ron`, `sim/content/` (schema, validation), `CONTENT_GUIDE.md` |
| Run flow, transitions, saving | `src/session.rs`, `src/persistence/`, `src/settings.rs` |
| Courtyard hub | `src/hub.rs`, `src/ui/plates.rs`, `src/ui/hub_ui.rs`, `assets/content/shapes/hub.ron` |
| HUD, title, death, pause menu | `src/ui/mod.rs` (very large: outline it first) |
| Other screens | `src/ui/`: `loadout.rs`, `board.rs`, `gallery.rs`, `tricks.rs`, `kit.rs`, `slab.wesl` |
| Achievements, profiles, leaderboards | `src/`: `achievements.rs`, `tricks.rs`, `profiles.rs`, `online_boards.rs`; `backend/` |
| Drawing the room | `src/arena/` (`furniture.rs` clutter; `landmarks.rs` pillars, walls, paving), `src/archways.rs`, `src/pedestals.rs` (door demos, run by `sim/pedestal.rs`) |
| Drawing bodies, shells, skater | `src/entities/`, `src/shells/`, `src/player/` |
| Effects, shaders, colours, camera | `src/vfx/`, `src/shading/`, `src/style.rs`, `src/mesh.rs`, `src/camera/`, `sim/framing.rs` |
| Input and rumble, sound | `src/input/`, `src/audio/` (`dsp.rs` synth, `music.rs`) |
| Practice room (F1) | `src/sandbox/` |
| Startup, demo player, bench, frame cap | `src/main.rs`, `sim/script.rs`, `src/diagnostics.rs`, `src/frame_cap.rs` |
| Releases | `packaging/package.sh`, `.github/workflows/release.yml` |
| Tests | `crates/sim/tests/`: `gameplay`, `verbs`, `phase5` (worldgen, Wardens, petals), `rooms`, `content`, `robustness`, `adversarial` |

## Docs

- `SPEC.md` is the original design. `DESIGN_V2.md` is newer and wins where they differ.
  `PROGRESS.md` holds decisions, open items and how to run. If a doc contradicts the code, say
  so instead of changing the code to match.
- After a change, edit `PROGRESS.md` only for what stays true (a decision, an open item, a new
  feature), in a line or two. Add a dated summary of the work, under ten lines, at the top of
  `HISTORY.md`. Read `HISTORY.md` only to find out why something is the way it is.

## Rules

- All spec phases are done. Change what was asked for and no more.
- Bevy is 0.20.1, newer than most training data. Check every API by searching
  `~/.cargo/registry/src/*/bevy*-0.20.1` instead of relying on memory.
- `crates/sim` must not depend on Bevy.
- No pairwise entity checks (`if shell == X && hazard == Y`); use tags and verbs.
- The look is a matte, faceted low-poly diorama: flat colour per face, no grain or noise
  textures, nothing glossy or metallic. Glow marks what matters in play. Model new shapes from
  image references. Serious, not cartoonish; ancient stone with old machinery in it. The jokes go
  in the text. Read `DESIGN_V2.md` section 0 before work on looks, lore or wording.
- Build new UI from `src/ui/kit.rs`, the only place its colours and cuts are set. Text is
  Figtree.
- Never rewrite a material every frame (see `recolor` in `src/style.rs`). Weld static arena
  parts into one mesh per material (`Builder::add`).
- Build output lives on a capped image set by `.cargo/config.toml`. Do not change it.
- `cargo run` opens a fullscreen window on the owner's desktop. Only do that when asked to
  verify visuals, and use `--windowed --demo --screenshot <path>` so it closes itself (more
  flags: `PROGRESS.md`, "Running").

## The gate

Zero warnings from `cargo fmt --check`, `cargo check`, `cargo test`,
`cargo clippy --all-targets -- -D warnings` and `cargo run -- --smoke-test`.

## Committing work

Every agent, including subagents, must commit its completed changes after verification unless
the owner asks otherwise. Stage only your own changes, preserve unrelated work, and report
the commit hash and any checks that could not run.
