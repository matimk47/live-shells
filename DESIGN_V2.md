# Live Shells & Recall — V2 Design Blueprint

Follow-on design extending [SPEC.md](SPEC.md) with diegetic Hub progression, clip switching,
new gamemodes, challenge seals, trick pop-ups, achievements, profiles, cosmetics, and global
leaderboards.

> Status: Approved by owner (2026-12-20). Implemented incrementally in order below.

---

## 0. World, Voice & Style (owner, 2026-12-22)

- **Who you are:** an immortal ancient, clearing out your own ruins. You cannot die, only wake up in
  the courtyard again. The courtyard is home and is being put back in order. Wardens and constructs
  are your old staff and no longer know you. The shells are yours and always come back.
- **What you look like:** an armoured scholar, and plainly not human. Long robe with dark plates over
  it, a tome and scrolls on the belt, an armillary ring behind the hood, and an astrolabe dial with
  one lit slit where a face would be. (A jackal construct was tried and turned down.)
  It moves like an old scholar conducting: left hand behind the back, right hand doing the work,
  unhurried between gestures.
- **Ancient plus sci-fi:** the ruins were advanced machinery all along. Carved stone and bronze
  first, with thin lines of light in cut channels where something still runs. No chrome, screens,
  holograms or modern gear.
- **Constructs** share a kit of machine parts: toothed bronze rings, hinge drums and thin amber slits.
  Amber, never shell cyan. Each must still be told apart from directly above.
- **Serious world, tired narrator:** nothing is drawn as a cartoon (no candy colours, big round eyes
  or bouncy shapes). The humour is in the words: deadpan, someone very old doing the cleaning,
  with references and tropes. Titles may joke. The line saying what to do is always plain.
- **Colour:** rooms are quiet so that shells, danger and working machinery are the bright things.
  Each region keeps its own hue.
- **UI:** stylised like *Hades*, built only from `src/ui/kit.rs`: dark stone panels with scooped
  corners and a bronze inlay lit in places, rows with pointed ends, sandstone for headings and focus.
  Shell icons are two flat tones with an ink outline, in a round bronze seal. The drawing says what
  the shell does.
- **Achievements:** every one is a ladder of at least three tiers of one stat. Defeating enemies
  earns a title, shown beside the player's name in Stats.

---

## 1. Clip Pacing, `RB`/`LB` Switching & `Y` Loadout UI

### Default Endless (Option A)
- **Clip size:** Starts at **`2`**, caps at **`4`** (spaced unlocks across regions: `depth 0 → 2`,
  `depth 6 → 3`, `depth 11 → 4`).
- **Unique shells:** Default Endless doors prioritize unique shells not already in the clip.
- **`RB` / `LB` (`E` / `Q` / Mouse Wheel):** Moves the **primed cursor** forward/backward across
  currently `Idle` shells while physical slots stay pinned so muscle memory holds.
  - Firing launches the primed shell and advances right to the next `Idle` shell.
  - Recalling resets the cursor to your **last manually chosen opener** (default slot `0`),
    so repeating your favorite combo requires zero re-tapping.
- **Full-clip door swaps:** Stepping through a shell gate replaces the **currently primed slot**
  (tap `RB`/`LB` before entering to choose which shell gets swapped). When the clip is full, a
  **Keep Clip / Refine** option is planned alongside shell gates.

### Pro / 20-Chamber Ascent / Custom Modes
- Engine hard ceiling stays **`MAX_CLIP = 7`** in `sim::tuning::shell`.
- Advanced modes allow **clip sizes `5–6+`** and **duplicate shells**.
- **`Y` (or `Tab` / `C` on KBM) opens the Clip / Loadout UI:**
  - Calm slate overlay pausing combat cleanly.
  - Shows all carried shells with icons, behavior tags, and slot order.
  - **Drag-and-drop (mouse) or D-pad/stick swap (controller)** to reorder slots, inspect each
    shell's mechanics, and choose the default opener slot.

---

## 2. Diegetic Hub ("The Sanctum Courtyard")

- Replaces the bare figure-8 room on boot (fixing the bug where the skater could clip into walls
  depending on the room shape).
- Live sunlit courtyard with an open center oval and five clear sightlines:
  - **North:** Grand **Normal Run Gate** (straight ahead, ~1.5 s from boot to play).
  - **North-East:** **Resume Gate** (visible when active profile has a saved run).
  - **East:** **Mode Gates** + ring of **Challenge Seal Braziers** (toggle by skating/shooting).
  - **West:** **Trophy Gallery** (achievement relics) & **Leaderboard Monolith** (Global / Local / PB).
  - **South:** **Profile Mirror & Shrines** (switch profile, edit nickname, cloak color, shader finish)
    + **Practice Post** for testing `RB`/`LB` combos.
- **Drop-in animation:** Launching a run, restarting, or respawning drops the skater cleanly from
  above (~0.42 s) with growing contact shadow, landing squash, dust ring, and stone thump.

---

## 3. Core Gameplay Refinements

- **Non-repeating Wardens:** Seeded **Warden bag/deck** persisted in `RunState` / `RunSave`. Every
  Warden appears once before reshuffling, and the first of a new bag never matches the previous one.
- **Uncapped Combo:**
  - No `MAX_COMBO` cap (visual pulse intensity soft-caps so large numbers stay readable).
  - Freezes during room clear (`world.cleared`), transitions (`Exiting`/`Entering`), and Pause.
  - **Endless & 20-Chamber Ascent:** No combat decay timer — resets only on `PlayerHit`.
  - **Blitz (timed):** Keeps a forgiving `6.0 s` active-combat decay timer.
- **Near-Miss / Dodge (`CLOSE CALL`):** Dashing past an active enemy shot, Prism Lancer laser, or
  charging Ember Charger within a tight grace margin emits `Event::NearMiss`, awards bonus score,
  bumps combo, plays a chime, and counts toward dodge achievements.

---

## 4. Gamemodes & Challenge Runs (`RunRules`)

- **Endless (Standard):** Chill 3-region loop, Wardens every 5 chambers, unique `2 → 4` clip, auto-saved.
- **20-Chamber Ascent (Roguelike Run):** Structured 20-chamber run ending on a Sanctum Finale +
  Victory screen. Enables `5–6` clip, duplicates, `Y` organization, Frame Mod upgrade shrines
  (`superheated_bounce`, `wide_catch`, `catch_shockwave`, plus future mods), and Risk/Repair forks.
- **Warden Gauntlet (Boss Rush):** Back-to-back Wardens scored by clear time and damage taken.
- **Blitz (10-Chamber Sprint):** Timed sprint with combat combo decay for high-tempo rivalry.
- **Daily Courtyard:** Deterministic UTC date-seeded run shared by all players. The day also sets
  two challenges and the three starting shells; the courtyard's own challenges do not apply.
- **Practice / Sandbox:** Existing F1 sandbox yard (never submits scores or achievements).
- **Challenge Seals:** Combinable Hub braziers + named presets (*Pure Kinetic*, *One Shell*,
  *Glass Petal*, *All Risk*, *Ricochet Only*, *Locked Loadout*, *Bowling Alley*, *Conductive*).

---

## 5. Trick Pop-Ups & Courtyard Restoration

- **Trick pop-ups** (brief, minimal, under the top-center combo meter): `DOUBLE SKEWER`,
  `TRIPLE SKEWER`, `GRAND SKEWER`, `CLOSE CALL`, `PERFECT CATCH`, `BOULDER CRUSH`, `CLIFF PUNT`,
  `REFLECT KILL`, `CHAIN BLAST`, `UNSCATHED`.
- **Achievements as Hub Progression:** The Courtyard begins weathered/partially dark and is
  permanently restored as achievements unlock:
  - Early milestones → outer lanterns & broken flagstones repaired.
  - First Warden → East Mode Gates (*Warden Gauntlet*, *Blitz*) restored.
  - Region 2 / 3 clears → central fountain & flowering planters restored.
  - Trick milestones → Trophy Gallery statues & Challenge Seal Braziers lit.
  - 10-chamber / 3-Warden milestone → *20-Chamber Ascent* gate reconstructed.
  - Mastery feats → Gold/Silver/Holographic/Polychrome/Negative character shaders & brass inlays.

---

## 6. Profiles, Cosmetics & Global Leaderboards

- **Persistence layout** (backward-compatible migration from `run.save`):
  - `live-shells/settings`
  - `live-shells/profiles.index`
  - `live-shells/leaderboards.dat`
  - `live-shells/pending_scores.dat`
  - `live-shells/profiles/<id>/profile.dat` (UUID, editable nickname 2–16 chars, cloak color,
    shader finish, achievements, hub repairs, lifetime stats)
  - `live-shells/profiles/<id>/run.save`
- **Editable Nicknames:** Reuses Bevy 0.20.1 `TextInput`/`EditableText` widget (already used for
  `FrameCap`), plus random callsign button for gamepad-only couch play.
- **Character Shaders:** Reuses existing `EditionMat` (`src/shading/edition.wesl`):
  Matte recolors, Silver Foil, Sunlit Gold Foil, Holographic, Polychrome, and Negative.
- **Global Online Leaderboards (Free Hosting):**
  - Recommended free tier: **Cloudflare Workers + D1** (SQLite at the edge, HTTPS out of the box,
    generous free quota, zero idle spin-down).
  - Endpoints: `POST /v1/scores`, `GET /v1/scores?mode=...&challenge=...&limit=50`, `GET /v1/daily`.
  - Offline-first: local `leaderboards.dat` always works immediately; failed uploads queue in
    `pending_scores.dat` and retry automatically.
  - Server enforces basic score/time/depth sanity bounds, game version check, and HMAC integrity
    tag; `Sandbox`/`Demo` never submit.

---

## 7. Implementation Order

1. **Step 1 (Current):** Clip pacing (`2 → 4` Endless, unique preference), `RB`/`LB` cursor switching
   + opener memory + `swap_shells` API + replace-primed door swap, persisted Warden bag, uncapped
   combo (frozen on clear/transitions, no combat decay in Endless), `NearMiss` (`CLOSE CALL`) dodge
   event, and drop-in start/restart animation.
2. **Step 2:** `Y` Clip/Loadout UI (inspect, drag-and-drop & controller reorder, pick opener).
3. **Step 3:** Profiles, editable nicknames, cosmetic recolors & `EditionMat` skater shaders, and
   local persistence migration.
4. **Step 4:** Diegetic Hub Courtyard (`hub.ron`), Resume/Mode/Practice stations, and weathered →
   repaired progression visuals.
5. **Step 5:** Trick pop-ups, Achievements tracker, and permanent Hub unlocks.
6. **Step 6:** `RunRules`, **20-Chamber Ascent**, Warden Gauntlet, Blitz, Daily, Challenge Seals.
7. **Step 7:** Cloudflare Workers + D1 global leaderboard service + async offline-first client.
