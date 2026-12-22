# Combat roadmap for Live Shells & Recall

Planned work, 2026-12-20. Gameplay is unchanged. All timings and distances below are starting points for playtesting.

## Plan 1 — Controller aiming

The player picks the angle. Help them hold it while skating and see where a shot will go.

1. Map the right stick through the camera at the skater's position so the aim matches the direction on screen. Leave movement and mouse input alone. Check all eight compass directions at the center and edges of the room.
2. Keep full stick travel responsive. At partial travel, damp small angular changes for fine adjustment. Retain the last direction on release and filter the stick's snap back to center. Test quick reversals for lag.
3. Preview the next available shell using the same launch direction, collision radius, surfaces and flight rules as firing. Stop at the first uncertain interaction, including a moving target. Avoid drawing a straight bank for a curved shell.
4. Playtest with target magnetism off on controller. Compare against the current assist in direct fire, a deliberate near miss for a rear recall, and a bank past a nearer enemy. If needed, try optional aim stabilization and a light rumble when a bank lines up. Never steer a valid bank into a direct shot. Consider a separate Focus control only if fine adjustment still needs it.

### Keep the guide quiet

| Player action | Visible guide |
| --- | --- |
| Right stick at rest or turning quickly | Keep the existing four short aim dashes. |
| Hold a steady direction for about 0.18 s at any stick depth | If a bank is possible, replace the dashes with a thin trail of spaced dots to the first bounce, one hollow diamond there and up to 3 m of fainter exit dots. Otherwise keep the short dashes. |
| Fine-tune that bank | Keep the guide stable through small corrections. A predicted hit can fill the existing diamond. No extra enemy outline, text, glow or second bounce in normal play. |
| Fire, release the stick or turn away | Fade the extension within 0.1 s. Hide the firing guide entirely when no shell is ready. |
| Hold recall | Immediately hide the firing guide. Show only the existing recall paths alongside threats. |

Use the player's shell color and keep the guide dimmer than enemy warnings. Draw threats over it and leave a small gap in the dots around a crossing bullet or warning. Never fade a hostile shot. Offer a short-dashes-only setting. Try a second bounce in practice only if the first preview proves insufficient.

**Clutter check.** Compare short dashes and the new guide on the same crowded practice setup with a Sentinel fan, Bell-Drone burst and a mirror. Repeat at couch distance in daylight, night and Pixel mode. Check bank accuracy, missed warnings and hits taken while aiming. Include switching to recall mid-volley. Keep the extension opt-in if players lose track of threats more often or the projected path flickers as they skate.

## Plan 2 — Enemies and Wardens

The combat design below is approved. After the controller playtest, start with bullet visibility and attack warnings. Repeat the clutter check with those cues before adding the new attacks.

Give the skater a reason to leave a shell out. The best moment in a room should be seeing an attack coming, skating to a better angle and pulling the shell home through the problem. A player with only Kinetic should always have a way through.

### 1. Two new regular enemies

The six current enemies already chase, swarm, guard, fire down a lane, sweep a beam and surround the player with orbs. Add two that change how the player uses cover.

#### Bankshot Heron · Ranged · from depth 3 · 2 HP

A crooked stone bird perches beside a wall. It folds its long beak sideways to sight a single bank. The first encounter puts a pillar between bird and skater, with the bank clearly visible around the edge.

- Pick a clear route off one flat, non-mirror wall to the skater. Show both legs and mark the exact strike point with a double chevron. Spend 0.6 s adjusting, then hold the angle for 0.4 s. Fire one round at 11 m/s. Only this marked shot can bank there. Ordinary surfaces absorb it after the bank. Mirrors always turn it friendly.
- Skate inside the elbow of the path, or leave a shell beyond the second leg and recall across the incoming round. The bird stays put for 1.6 s after firing, long enough to line up a return hit.
- Skip corner grazes and routes with a very short leg (under 2 m). If the route disappears, fold the beak and move to another perch. Never substitute an unannounced direct shot. After 2.5 s with no bank anywhere it prowls and takes a straight shot with the full warning (added after playtesting).

#### Kiln Beetle · Guard · from depth 6 · 2 HP

A squat ceramic beetle carries a single clay pot in a forked back. It plants the pot on the floor where the skater was headed, making it risky to circle the same pillar forever.

- From clear sight, mark a walkable spot 0.25 s ahead of the skater. The beetle tips the pot forward for 0.8 s. The spot stays fixed. A hit during the tip cancels the drop. Otherwise the pot lands harmlessly and ticks for 1.2 s.
- Leave the 2 m circle, shoot the pot to snuff it, or lure a pursuer into the blast and skate out. A returning shell can break the pot and hit the beetle on the same pass. Snuffing is safe even at point blank.
- Use a breakable pot with a timed blast, without the explosive-on-death property. One live pot per beetle. Clear it on owner death or room clear. Allow 2.5 s before another windup. No contact damage from the pot.

Introduce each alone with familiar fodder, then pair the Heron with a Shield-Crab or the Beetle with Pebble-Bots. Cap each at one per room initially. Keep them out of Warden fights until their tells work in crowds.

### 2. Read the attacker, then the floor

In a silent clip, the player should be able to point at the attacker, the threatened space and the moment to dodge. Keep the existing attack cadences for the first pass.

| Beat | On the attacker | In the arena |
| --- | --- | --- |
| Windup | Two bright brackets close around the muzzle as time runs out. | Thin broken marks show the predicted path. A fixed outer ring gives a blast's full reach from the start. |
| Committed | Brackets meet with a short wooden click. | A pointed cap appears on each locked direction. Keep the path broken until release. |
| Live | One recoil pose and a distinct firing sound. | Remove the prediction. Solid cores, beams or a filled impact rim show what hurts now. |
| Recovery | Weapon droops or opens. | Clear all spent warnings. A stun or death also clears pending warnings immediately. |

Only show commitment once the attack really stops tracking. Let a solid edge with a dark backing carry the signal in bright light. Use the player's selected warning palette. No full-screen flash. Keep the player's recall preview visually distinct and never let it hide a live threat.

| Enemy | Specific change |
| --- | --- |
| Stone Sentinel | Keep the 0.85 s windup and final 0.25 s aim lock. Trace all three lanes separately at −16°, 0° and +16° with actual projectile clearance. Currently the side lanes borrow the middle lane's length. |
| Bell-Drone | Replace the growing ring with five short spokes showing the gaps. Slow to a hover and freeze the five firing angles for the last 0.25 s of its 0.85 s windup. Fire along those spokes. |
| Ember Charger | During its 0.5 s crouch, show a short, broad wedge toward its predicted launch heading. Keep it open because the rush can steer. During the rush, draw the true moving blast radius, currently shown at 72%. |
| Prism Lancer | Keep the cover-aware warning beam. Put two small chevrons on the sweep side at the muzzle. If a parked shell blocks it, put a stop bar there and update as soon as the shell moves. |
| Crab and Pebble-Bot | Keep a persistent toothed contact edge. Don't give constant contact damage a countdown. |
| Heron and Beetle | Use a corner mark for the bank and a fixed ring with a shrinking inner timer for the pot. Give the harmless landing a soft clunk distinct from detonation. |

**Crowd rule.** Stagger new windup starts if three attacks would commit across the skater within 0.2 s. Defer the third by 0.3 s and re-aim before starting. Never delay a warning already shown. Try this only if the individual cues still overlap badly in playtests.

### 3. Follow a bullet through a turn

**Keep the silhouette. Change the allegiance cue.** The current renderer gives Darts, Chimes, Bastion stones and Prisms four different finishes, then swaps all four for the same small shell mesh on reflection. A player can lose the very object they were tracking.

- Give every hostile shot a steady ivory center, a thick vermilion band in the default palette and a thin dark outer edge. Keep its characteristic fins, facets or bell shape outside the center. Use matte faces and reserve glow for the center. Rotation can move fins, never the apparent size or brightness of the center.
- The solid center represents the existing 0.22 m damage radius. A non-damaging outline can expand to keep the whole mark at least 8 screen pixels across at the widest normal camera. Check at low resolution before tuning. No change to hitboxes.
- A short tapered tail shows the last 80 ms of actual travel, capped at 1.2 m. At contact, pin a vertex to the hit point. Fade the old leg and grow the new one immediately. Keep the head above particles and the tail below it. A tiny V at the impact lasts 0.12 s. No duplicate head or radial spark shower.
- On conversion, retain the same shape, size and motion. Swap the closed danger band for two open arcs in the player's shell color and play a high glass ping. Even in grayscale the ring now has gaps. End the hostile tail at contact. Never show a hostile frame on the outgoing friendly leg.

| Contact | Result | What to expect |
| --- | --- | --- |
| Ordinary cover | Absorbs a normal shot | Tail terminates, no turn mark |
| Heron's marked bank | One hostile turn at unchanged speed | Double chevron on the wall, closed band stays closed, dry knock |
| Mirror panel or reflector body | Turns the shot friendly | Open arcs immediately, can hit foes, stays friendly through further reflections |
| Moving player shell, including recall | Cuts the shot | Head disappears, two small chips fall away |

Today a mirror wall adds 15% speed and a reflector body preserves speed. Start with the existing physics and compare them side by side. If the speed change still makes a shot hard to follow, test preserving speed on both surfaces as a separate balance change.

Use one simulation trace for preview and contact, including radius, actual blocking bodies and the first surface reached. Record the contact position and allegiance on each side of a turn. Keep a stable shot identity across render frames so deleting a nearby bullet cannot splice two trails. Pool trail geometry and reuse materials. Keep the readability cues when bloom, point lights and sound are absent.

### 4. Three Wardens, three decisions

Keep current health, room cadence and the Warden rotation. Change one rule in each fight before increasing speed or density. Finish the current attack before changing phase. Use the same warnings as regular enemies and leave a recoverable mistake in every pattern.

#### Bastion Crab — Which side do I want open?

Keep its three rotating plates, hittable gaps and Heavy bypass. Replace every other radial burst with a **brace**.

1. The Crab plants its feet for 1.2 s, points one plate at the skater and stops turning. A seam opens exactly opposite that plate, in the rear gap. Three short fan marks show the pending attack from the front.
2. Keep firing into the ordinary gaps for steady damage, or skate to put a shell directly behind the Crab. Any damaging hit in the marked rear arc (±25°) snaps the brace. A recall through the back is the easiest way to score it from safety in front.
3. Success cancels the fan and folds all plates for 1.5 s. On a miss, the Crab fires the advertised fan and resumes rotating. Keep the existing radial volley on alternate cycles, with a spoke for each shot.
4. Below half health, show a rotation arrow and turn the plates one sixth of a revolution **before** planting. This moves the opening to a flank. Keep the full 1.2 s once planted. Drop the current extra aimed trio layered over the radial burst.

**First prototype.** Put a shell past the Crab's left shoulder, skate right until the preview crosses the seam, then release. If a player can stand still and repeatedly trigger the opening from the front, check that the hit uses the incoming side at contact.

#### Twin Pendulums — Do I split damage or risk the finish?

Keep the four-second revive. Show two health arcs with matching patterns on the bells. On a knockdown, the fallen bell leaves a hollow base with four visible ticks that disappear one per second. It currently returns at full health.

- Alternate their bursts. Every second exchange, both swing to opposite ends of a clear lane and hold for 1.2 s. Two matching inward-facing marks invite a single recall through both. The line between them is safe to cross.
- If the same returning shell damages both during this hold, both bells fall silent for 1 s and skip their next paired attack. Resolve this before starting a survivor attack if the hit downs one. Reward once per hold.
- Bring both low together for a safe finish, or down one early and race the clock. The survivor swings toward its partner's base before firing a clearly aimed fan, giving the skater a predictable final shot. If the timer expires, let the pair reset their rhythm before attacking.

#### Prism Weaver — Where should I stand when it fires?

The original spec describes rotating mirror walls. The current behavior fires a seven- or nine-shot fan with five warning lines, then adds a separate unannounced ring below half health. The Weaver itself is a reflector. This proposal brings back the mirror idea.

- Place one short mirror panel in a clear lane. During 1 s of aim the Weaver holds still. A center notch shows where the mirror normal points. Skate **past the panel** to line up the Weaver, mirror and skater. The center bolt can now bounce straight back. Lock for the last 0.35 s and show the reflected leg with open arcs.
- A successful return interrupts the next volley and leaves the Weaver grounded for 1.5 s. Alternatively, dodge the fan and attack directly or recall over the panel. Keep every direct damage route viable.
- Below half health the panel moves between two marked sockets during recovery. Show the next socket before moving, then plant it before aim begins. Replace the unannounced ring with this relocation. Generate the fan and every warning from the same angles.
- A friendly shot must damage the Weaver before its reflector can turn that shot away. Today the shot loop tests reflectors first. Implement the interaction for friendly shots hitting any damageable reflecting foe. Validate a clear return lane and a reachable aiming spot, or use a fully previewed direct fan for that cycle.

### Prototype and playtest

1. **Start in practice.** Put a Sentinel by a pillar and mirror. Test the three lane endpoints, clear allegiance change and recall slice before adding any new pressure. Repeat with a Bell-Drone and recall preview active.
2. **Try the Crab next.** Use basic Kinetic only. Test a successful rear recall, a missed brace, a Heavy hit through a plate and a phase change mid-warning. Compare damage taken and fight length against the current encounter. Aim for one deliberate opening by the second brace.
3. **Introduce the Heron, then the Beetle.** Teach one in isolation before mixing. Check blocked banks, corner impacts, a snuffed pot on the final tick, owner death and clear-room cleanup. A cut or canceled attack must never leave a damaging ghost.
4. **Finish the Twins and Weaver.** Test simultaneous knockdown, timeout, friendly return, interrupted windup and missing panel space. Verify every encounter can end without the special move or a particular loadout.

For the visual pass, watch from couch distance at the widest camera in daylight, night, Pixel and 8-bit modes. Pause just before and after a turn with audio muted. Ask a fresh player to identify the dangerous shots and point to their next direction. Target 9 correct answers out of 10 across mixed clips, then repeat in grayscale. These checks are proposed, not measured.
