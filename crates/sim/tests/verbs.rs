//! Tags and verbs, hazards, enemies, shells, mods and their pedestals, on shipped content.

use std::path::{Path, PathBuf};

use glam::Vec2;
use sim::arena::{Arena, WallSeg};
use sim::content::{Tag, WallKind};
use sim::entity::{Body, Cause, Damage, Ink, Mark, Outcome, Tags};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::pedestal::Pedestal;
use sim::registry::Catalog;
use sim::shell::ShellState;
use sim::tuning::{combat, player, shell, world as rules};
use sim::world::Shot;

const DT: f32 = 1.0 / STEP_HZ as f32;

fn content_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content")
}

fn catalog() -> Catalog {
    Catalog::load(&content_root()).unwrap_or_else(|e| panic!("{e:#?}"))
}

/// A bare square with the skater near the bottom, aim assist off and nothing able to hurt.
fn room() -> Game {
    let boundary = [(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)];
    let arena = Arena {
        boundary: boundary.into_iter().map(Vec2::from).collect(),
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    game.set_clip_size(3);
    game.tunables.assist_strength = 0.0;
    game.player.invuln = 1e9;
    game
}

fn place(game: &mut Game, catalog: &Catalog, id: &str, x: f32, y: f32) -> u32 {
    game.spawn_entity(catalog, id, Vec2::new(x, y), Vec2::Y)
        .unwrap_or_else(|| panic!("no entity `{id}`"))
}

fn body(game: &Game, uid: u32) -> Option<&Body> {
    game.world.get(uid).map(|e| &e.body).filter(|b| b.alive())
}

fn run(game: &mut Game, secs: f32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..(secs * STEP_HZ as f32).round() as u32 {
        game.step(&Input::default(), DT, &mut events);
    }
    events
}

fn step(game: &mut Game, input: Input) -> Vec<Event> {
    let mut events = Vec::new();
    game.step(&input, DT, &mut events);
    events
}

fn fire(game: &mut Game, x: f32, y: f32) -> Vec<Event> {
    step(
        game,
        Input {
            fire: true,
            aim: Some(Vec2::new(x, y)),
            ..Input::default()
        },
    )
}

fn recall(game: &mut Game) -> Vec<Event> {
    step(
        game,
        Input {
            recall_released: true,
            ..Input::default()
        },
    )
}

/// Puts a shell at rest somewhere without flying it there.
fn rest(game: &mut Game, slot: usize, x: f32, y: f32) {
    let shell = &mut game.shells[slot];
    shell.state = ShellState::Sitting;
    shell.pos = Vec2::new(x, y);
    shell.prev_pos = shell.pos;
    shell.vel = Vec2::ZERO;
    shell.age = 1.0;
}

/// Every warning lane on the floor, muzzle first.
fn lanes(game: &Game) -> Vec<(Vec2, Vec2)> {
    game.marks()
        .iter()
        .filter_map(|m| match *m {
            Mark::Lane { a, b, .. } => Some((a, b)),
            _ => None,
        })
        .collect()
}

/// Steps until `attacker` commits, then until it attacks. Returns the lanes it committed to
/// and the step's events.
fn watch_attack(game: &mut Game) -> (Vec<(Vec2, Vec2)>, Vec<Event>) {
    let mut committed = None;
    for _ in 0..(12.0 * STEP_HZ) as u32 {
        let events = step(game, Input::default());
        if events.iter().any(|e| matches!(e, Event::Committed { .. })) {
            committed = Some(lanes(game));
        }
        if events.iter().any(|e| matches!(e, Event::Attacked { .. })) {
            return (committed.expect("it commits before it attacks"), events);
        }
    }
    panic!("nothing attacked");
}

/// Whether every shot just fired leaves its muzzle along one of the lanes shown.
fn shots_follow(game: &Game, shown: &[(Vec2, Vec2)]) -> bool {
    game.world.shots.iter().all(|shot| {
        shown
            .iter()
            .any(|(a, b)| (*b - *a).angle_to(shot.vel).abs() < 0.01)
    })
}

#[test]
fn a_volley_goes_exactly_where_its_committed_lanes_showed() {
    let c = catalog();
    for (id, shots) in [("stone_sentinel", 3), ("bell_drone", 5)] {
        let mut game = room();
        place(&mut game, &c, id, 0.0, -5.0);
        let (shown, _) = watch_attack(&mut game);
        assert_eq!(shown.len(), shots, "{id}");
        assert_eq!(game.world.shots.len(), shots, "{id}");
        assert!(shots_follow(&game, &shown), "{id}");
    }
}

#[test]
fn each_lane_of_a_fan_is_cut_by_its_own_cover() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "stone_sentinel", 0.0, -6.0);
    // Stands in one side lane only.
    place(&mut game, &c, "stone_boulder", 2.8, 2.0);
    let (shown, _) = watch_attack(&mut game);
    let lengths: Vec<f32> = shown.iter().map(|(a, b)| a.distance(*b)).collect();
    let short = lengths.iter().filter(|&&l| l < 12.0).count();
    assert_eq!(short, 1, "{lengths:?}");
}

#[test]
fn a_mirrored_shot_remembers_where_it_turned() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "prism_mirror", 0.0, -4.0);
    game.world
        .shots
        .push(Shot::new(Vec2::new(0.0, 0.0), Vec2::new(0.0, -10.0)));
    let events = run(&mut game, 0.6);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ShotTurned {
            converted: true,
            ..
        }
    )));
    let shot = game.world.shots.first().expect("still flying");
    assert!(shot.friendly);
    let turn = shot.turn.expect("it turned");
    assert!(!turn.was_friendly);
    assert!(turn.incoming.y < 0.0 && shot.vel.y > 0.0, "{turn:?}");
    assert!(
        turn.at.y > -4.0,
        "the contact is on the near face: {turn:?}"
    );
}

/// Steps until the Bastion Crab is braced. Returns the direction of the seam at its back.
fn braced(game: &mut Game) -> Vec2 {
    for _ in 0..(20.0 * STEP_HZ) as u32 {
        step(game, Input::default());
        if let Some(seam) = seam(game) {
            // Let the plates swing into place.
            run(game, 0.3);
            return seam;
        }
    }
    panic!("it never braced");
}

fn seam(game: &Game) -> Option<Vec2> {
    game.marks().iter().find_map(|m| match *m {
        Mark::Arc {
            from,
            sweep,
            arrow: false,
            ..
        } => Some(Vec2::from_angle(from + sweep / 2.0)),
        _ => None,
    })
}

/// A plain shell's blow arriving from `side`.
fn blow_from(game: &mut Game, uid: u32, side: Vec2) -> Outcome {
    let damage = Damage {
        amount: 1.0,
        side,
        tags: Tags::default(),
        cause: Cause::Shell,
    };
    game.world.apply_damage(uid, damage, &mut Vec::new())
}

fn folded(game: &Game, uid: u32) -> bool {
    body(game, uid)
        .and_then(|b| b.shield_plates)
        .is_some_and(|(_, _, half)| half == 0.0)
}

#[test]
fn a_hit_into_the_seam_snaps_the_brace_and_cancels_the_fan() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "bastion_crab", 0.0, -5.0);
    let seam = braced(&mut game);
    let to_skater = (game.player.pos - body(&game, crab).unwrap().pos).normalize();
    assert!(
        seam.dot(to_skater) < -0.9,
        "the seam is at its back: {seam}"
    );
    assert_eq!(lanes(&game).len(), 3);
    assert_eq!(blow_from(&mut game, crab, seam), Outcome::Damaged);
    assert!(folded(&game, crab));
    let events = run(&mut game, 1.3);
    assert!(
        !events.iter().any(|e| matches!(e, Event::Attacked { .. })),
        "{events:?}"
    );
    // Folded plates stop nothing.
    assert_eq!(blow_from(&mut game, crab, -seam), Outcome::Damaged);
}

#[test]
fn every_brace_opens_at_the_back_however_the_plates_stood() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "bastion_crab", 0.0, -5.0);
    for _ in 0..4 {
        let seam = braced(&mut game);
        let at = body(&game, crab).unwrap();
        let to_skater = (game.player.pos - at.pos).normalize();
        assert!(seam.dot(to_skater) < -0.9, "{seam} against {to_skater}");
        // One plate faces the skater, square to the seam behind.
        let (plates, angle, _) = at.shield_plates.unwrap();
        let step = std::f32::consts::TAU / plates as f32;
        let off = ((-seam).to_angle() - angle + step / 2.0).rem_euclid(step) - step / 2.0;
        assert!(off.abs() < 0.02, "{off}");
        // Let the fan go before waiting for the next.
        run(&mut game, 1.2);
    }
}

#[test]
fn a_front_gap_does_not_snap_the_brace_and_a_miss_fires_the_fan_shown() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "bastion_crab", 0.0, -5.0);
    let seam = braced(&mut game);
    let gap = Vec2::from_angle(std::f32::consts::FRAC_PI_3).rotate(-seam);
    assert_eq!(blow_from(&mut game, crab, gap), Outcome::Damaged);
    assert_eq!(blow_from(&mut game, crab, -seam), Outcome::Deflected);
    assert!(!folded(&game, crab));
    let shown = lanes(&game);
    let mut fired = false;
    for _ in 0..(1.2 * STEP_HZ) as u32 {
        let events = step(&mut game, Input::default());
        if events.iter().any(|e| matches!(e, Event::Attacked { .. })) {
            fired = true;
            break;
        }
    }
    assert!(fired);
    let fan: Vec<_> = game
        .world
        .shots
        .iter()
        .filter(|s| s.left > rules::SHOT_SECS - 0.05)
        .collect();
    assert_eq!(fan.len(), 3);
    for shot in fan {
        assert!(
            shown
                .iter()
                .any(|(a, b)| (*b - *a).angle_to(shot.vel).abs() < 0.01)
        );
    }
}

#[test]
fn recalling_a_shell_through_its_back_snaps_the_brace() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "bastion_crab", 0.0, -5.0);
    let seam = braced(&mut game);
    let spot = body(&game, crab).unwrap().pos + seam * 4.5;
    rest(&mut game, 0, spot.x, spot.y);
    let mut events = recall(&mut game);
    events.extend(run(&mut game, 0.6));
    assert!(folded(&game, crab), "{events:?}");
}

#[test]
fn below_half_health_the_plates_turn_before_it_plants() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "bastion_crab", 0.0, -5.0);
    for e in &mut game.world.entities {
        e.body.health = e.body.max_health * 0.4;
    }
    let mut turned = false;
    for _ in 0..(20.0 * STEP_HZ) as u32 {
        step(&mut game, Input::default());
        turned |= game
            .marks()
            .iter()
            .any(|m| matches!(m, Mark::Arc { arrow: true, .. }));
        if let Some(seam) = seam(&game) {
            assert!(turned, "no turn was shown first");
            // A flank, rather than straight behind.
            let to_skater = (game.player.pos - body(&game, crab).unwrap().pos).normalize();
            let off_back = (-to_skater).angle_to(seam).abs().to_degrees();
            assert!((45.0..75.0).contains(&off_back), "{off_back}");
            return;
        }
    }
    panic!("it never braced");
}

fn destroyed(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::Destroyed { .. }))
        .count()
}

fn blow(amount: f32) -> Damage {
    Damage {
        amount,
        side: Vec2::Y,
        tags: Tags::default(),
        cause: Cause::Shell,
    }
}

#[test]
fn verbs_answer_to_tags_and_nothing_else() {
    let c = catalog();
    let mut game = room();
    let crystal = place(&mut game, &c, "amber_crystal", -8.0, 0.0);
    let boulder = place(&mut game, &c, "stone_boulder", 8.0, 0.0);
    let mut events = Vec::new();

    // Not movable: no force. Not breakable: no damage. Not conductive: no shock.
    game.world.apply_force(crystal, Vec2::X * 100.0);
    assert_eq!(body(&game, crystal).unwrap().vel, Vec2::ZERO);
    let outcome = game.world.apply_damage(boulder, blow(100.0), &mut events);
    assert_eq!(outcome, Outcome::Ignored);
    game.world.apply_shock(boulder, 5.0, &mut events);
    assert_eq!(body(&game, boulder).unwrap().stun, 0.0);
    assert!(events.is_empty(), "{events:?}");

    game.world.apply_force(boulder, Vec2::X * 12.0);
    assert_eq!(body(&game, boulder).unwrap().vel, Vec2::X * 2.0);
    game.world.pull_toward(boulder, Vec2::new(8.0, 5.0), 1.0);
    assert_eq!(body(&game, boulder).unwrap().vel, Vec2::new(2.0, 1.0));
}

#[test]
fn shock_arcs_between_conductive_neighbours() {
    let c = catalog();
    let mut game = room();
    let first = place(&mut game, &c, "bell_drone", -1.5, 0.0);
    let second = place(&mut game, &c, "bell_drone", 1.5, 0.0);
    let far = place(&mut game, &c, "bell_drone", 12.0, 0.0);
    let mut events = Vec::new();
    game.world.apply_shock(first, 1.0, &mut events);
    assert!(body(&game, first).is_none(), "one point of shock breaks it");
    let neighbour = body(&game, second).unwrap();
    assert!(
        neighbour.health < 1.0 && neighbour.stun > 0.0,
        "{neighbour:?}"
    );
    assert_eq!(body(&game, far).unwrap().health, 1.0);
}

#[test]
fn a_crystal_sets_off_its_neighbour() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "amber_crystal", 0.0, 0.0);
    place(&mut game, &c, "amber_crystal", 2.2, 0.0);
    let mut events = fire(&mut game, 0.0, -1.0);
    events.extend(run(&mut game, 1.0));
    assert_eq!(destroyed(&events), 2, "{events:?}");
    let blasts = events.iter().filter(|e| matches!(e, Event::Blast { .. }));
    assert_eq!(blasts.count(), 2);
}

#[test]
fn a_heavy_slug_moves_a_boulder_much_further_than_a_kinetic_shell() {
    let c = catalog();
    let travelled = |id: &str| {
        let mut game = room();
        assert!(game.load_shell(0, &c, id));
        let boulder = place(&mut game, &c, "stone_boulder", 0.0, 0.0);
        fire(&mut game, 0.0, -1.0);
        run(&mut game, 1.5);
        -body(&game, boulder).unwrap().pos.y
    };
    let light = travelled("kinetic_standard");
    let heavy = travelled("heavy_slug");
    assert!(light > 0.2 && heavy > light * 2.5, "{light} vs {heavy}");
}

#[test]
fn crab_armour_stops_light_shots_from_the_front_only() {
    let c = catalog();
    let shot_at = |shell_id: &str, facing: Vec2| {
        let mut game = room();
        game.load_shell(0, &c, shell_id);
        let crab = game
            .spawn_entity(&c, "shield_crab", Vec2::ZERO, facing)
            .unwrap();
        let mut events = fire(&mut game, 0.0, -1.0);
        events.extend(run(&mut game, 0.35));
        (body(&game, crab).map_or(0.0, |b| b.health), events)
    };
    let (health, events) = shot_at("kinetic_standard", Vec2::Y);
    assert_eq!(health, 2.0);
    assert!(events.iter().any(|e| matches!(e, Event::Deflected { .. })));
    assert_eq!(
        shot_at("kinetic_standard", Vec2::NEG_Y).0,
        1.0,
        "from behind"
    );
    assert_eq!(shot_at("heavy_slug", Vec2::Y).0, 1.0, "a heavy blow");
}

#[test]
fn recalling_from_behind_gets_past_the_shield() {
    let c = catalog();
    let mut game = room();
    let crab = place(&mut game, &c, "shield_crab", 0.0, 0.0);
    rest(&mut game, 0, 0.0, -5.0);
    recall(&mut game);
    run(&mut game, 0.6);
    assert_eq!(body(&game, crab).unwrap().health, 1.0);
}

#[test]
fn a_rolling_boulder_crushes_what_it_hits() {
    let c = catalog();
    let mut game = room();
    let boulder = place(&mut game, &c, "stone_boulder", -5.0, 0.0);
    let crab = place(&mut game, &c, "shield_crab", 0.0, 0.0);
    game.world.apply_force(boulder, Vec2::X * 48.0);
    let events = run(&mut game, 1.0);
    assert!(events.iter().any(|e| matches!(e, Event::Smash { .. })));
    assert!(body(&game, crab).is_none(), "{events:?}");
}

#[test]
fn a_mirror_turns_a_shell_without_spending_a_bounce() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "prism_mirror", 0.0, 0.0);
    fire(&mut game, 0.0, -1.0);
    let events = run(&mut game, 0.4);
    assert!(events.iter().any(|e| matches!(e, Event::Bounced { .. })));
    assert!(game.shells[0].vel.y > 0.0 && game.shells[0].pos.y > 0.0);
    assert_eq!(game.shells[0].bounces, 0);
}

#[test]
fn a_chasm_takes_loose_things_but_neither_the_skater_nor_a_shell() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "chasm", 0.0, 0.0);
    let boulder = place(&mut game, &c, "stone_boulder", -6.0, 0.0);
    game.world.apply_force(boulder, Vec2::X * 40.0);
    rest(&mut game, 0, 0.5, 0.3);
    let events = run(&mut game, 1.5);
    assert!(events.iter().any(|e| matches!(e, Event::Fell { .. })));
    assert!(body(&game, boulder).is_none());
    assert!(game.shells[0].pos.length() >= 2.2 + shell::RADIUS, "rim");

    game.player.pos = Vec2::new(5.0, 0.0);
    for i in 0..360 {
        let input = Input {
            move_dir: Vec2::NEG_X,
            // Dashing at the edge must not get through either.
            dash: i % 110 == 0,
            ..Input::default()
        };
        step(&mut game, input);
        assert!(game.player.pos.length() > 2.19, "{}", game.player.pos);
    }
}

#[test]
fn a_geyser_supercharges_a_passing_shell_and_stuns_foes() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "thermal_vent", 0.0, 0.0);
    // Quiet at first.
    run(&mut game, 1.9);
    let drone = place(&mut game, &c, "stone_sentinel", 0.3, 0.0);
    assert_eq!(body(&game, drone).unwrap().stun, 0.0);
    run(&mut game, 0.6);
    assert!(body(&game, drone).unwrap().stun > 0.0);
    fire(&mut game, -0.12, -1.0);
    run(&mut game, 0.45);
    assert!(game.shells[0].overdrive);
}

#[test]
fn cutting_the_knot_drops_the_slab_on_whatever_is_under_it() {
    let c = catalog();
    let mut game = room();
    game.spawn_entity(&c, "rope_trap", Vec2::ZERO, Vec2::X);
    let turret = place(&mut game, &c, "stone_sentinel", 4.0, 0.0);
    let mut events = fire(&mut game, 0.0, -1.0);
    events.extend(run(&mut game, 0.3));
    assert_eq!(destroyed(&events), 1, "only the knot so far");
    assert!(body(&game, turret).is_some(), "the slab is still falling");
    events = run(&mut game, 0.5);
    assert!(body(&game, turret).is_none(), "{events:?}");
}

#[test]
fn a_turret_shows_its_line_long_enough_before_firing() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "stone_sentinel", 0.0, -4.0);
    let mut warned_at = None;
    let mut fired_at = None;
    for i in 0..600 {
        step(&mut game, Input::default());
        let telegraph = game.marks().iter().any(|m| matches!(m, Mark::Lane { .. }));
        if telegraph {
            warned_at.get_or_insert(i);
        }
        if let Some(shot) = game.world.shots.first() {
            let speed = shot.vel.length();
            assert!((combat::PROJECTILE_MIN_SPEED..=combat::PROJECTILE_MAX_SPEED).contains(&speed));
            fired_at = Some(i);
            break;
        }
    }
    let warning = (fired_at.unwrap() - warned_at.unwrap()) as f32 * DT;
    assert!(warning >= combat::TELEGRAPH_MIN_SECS, "{warning}");

    // A moving shell slices the center shot out of the 3-bolt fan.
    let mut events = fire(&mut game, 0.0, -1.0);
    events.extend(run(&mut game, 0.3));
    assert!(events.iter().any(|e| matches!(e, Event::ShotBroken { .. })));
    assert!(game.world.shots.len() < 3);
}

#[test]
fn one_hit_gives_a_moment_of_safety() {
    let c = catalog();
    let mut game = room();
    game.player.invuln = 0.0;
    place(&mut game, &c, "stone_sentinel", 0.0, -4.0);
    let events = run(&mut game, 12.0);
    let hits = events
        .iter()
        .filter(|e| matches!(e, Event::PlayerHit { .. }));
    assert!(hits.count() >= 1);

    let mut events = Vec::new();
    game.player.invuln = 0.0;
    game.player.hurt(Vec2::ZERO, &mut events);
    game.player.hurt(Vec2::ZERO, &mut events);
    let hits = events
        .iter()
        .filter(|e| matches!(e, Event::PlayerHit { .. }))
        .count();
    assert_eq!(hits, 1);
    assert!(game.player.invuln >= rules::HURT_INVULN_SECS - 0.001);
}

#[test]
fn ringing_out_a_drone_leaves_a_shimmer_to_collect() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "bell_drone", 0.0, 2.0);
    fire(&mut game, 0.0, -1.0);
    run(&mut game, 0.4);
    let shimmer = game.world.pickups.first().expect("a shimmer").pos;
    game.player.invuln = 0.0;
    game.player.pos = shimmer;
    let events = run(&mut game, 0.1);
    assert!(events.iter().any(|e| matches!(e, Event::Collected { .. })));
    assert!(game.player.invuln > 1.0);
}

#[test]
fn pebble_bots_close_in_as_a_herd() {
    let c = catalog();
    let mut game = room();
    let herd: Vec<u32> = [(-9.0, -8.0), (-5.0, -10.0), (-8.0, -12.0), (-4.0, -8.0)]
        .into_iter()
        .map(|(x, y)| place(&mut game, &c, "pebble_bot", x, y))
        .collect();
    let spread = |game: &Game| {
        let at: Vec<Vec2> = herd.iter().map(|&u| body(game, u).unwrap().pos).collect();
        let middle = at.iter().sum::<Vec2>() / at.len() as f32;
        let loose = at.iter().map(|p| p.distance(middle)).fold(0.0, f32::max);
        (loose, middle.distance(game.player.pos))
    };
    let before = spread(&game);
    run(&mut game, 5.0);
    let after = spread(&game);
    assert!(
        after.0 < 4.5 && after.1 < before.1 - 4.0,
        "{before:?} {after:?}"
    );
}

#[test]
fn clearing_the_last_foe_says_so_once() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "bell_drone", 0.0, 2.0);
    place(&mut game, &c, "amber_crystal", 10.0, 0.0);
    let mut events = fire(&mut game, 0.0, -1.0);
    events.extend(run(&mut game, 2.0));
    let cleared = events.iter().filter(|e| **e == Event::RoomCleared);
    assert_eq!(cleared.count(), 1, "hazards do not count");
}

#[test]
fn the_wire_cuts_what_neither_shell_touches() {
    let c = catalog();
    let struck = |first: &str| {
        let mut game = room();
        game.load_shell(0, &c, first);
        fire(&mut game, -1.0, -1.0);
        run(&mut game, 0.2);
        fire(&mut game, 1.0, -1.0);
        run(&mut game, 3.0);
        let (a, b) = (game.shells[0].pos, game.shells[1].pos);
        let between = (a + b) / 2.0;
        let post = game.add_target(between, Vec2::ZERO);
        recall(&mut game);
        run(&mut game, 1.0);
        body(&game, post).map_or(0.0, |b| b.health)
    };
    assert_eq!(struck("kinetic_standard"), 2.0, "neither path crosses it");
    assert!(struck("tether_shell") < 2.0);
}

#[test]
fn the_wire_works_whichever_shell_is_fired_first() {
    let c = catalog();
    for slot in [0, 1] {
        let mut game = room();
        game.load_shell(slot, &c, "tether_shell");
        fire(&mut game, -1.0, -1.0);
        run(&mut game, 0.2);
        fire(&mut game, 1.0, -1.0);
        run(&mut game, 3.0);
        let between = (game.shells[0].pos + game.shells[1].pos) / 2.0;
        let post = game.add_target(between, Vec2::ZERO);
        recall(&mut game);
        run(&mut game, 1.0);
        let health = body(&game, post).map_or(0.0, |b| b.health);
        assert!(health < 2.0, "tether in slot {slot}");
    }
}

#[test]
fn a_lone_tether_wires_back_to_the_skater() {
    let c = catalog();
    let mut game = room();
    game.set_clip_size(1);
    game.load_shell(0, &c, "tether_shell");
    rest(&mut game, 0, 0.0, -8.0);
    assert_eq!(wires(&game), 1);
    let post = game.add_target(Vec2::ZERO, Vec2::ZERO);
    recall(&mut game);
    run(&mut game, 1.0);
    // The shell's own blow is one of its two health; the wire is the other.
    assert!(body(&game, post).is_none());
}

#[test]
fn two_tethers_string_one_wire_between_them() {
    let c = catalog();
    let mut game = room();
    for slot in [0, 1] {
        game.load_shell(slot, &c, "tether_shell");
        rest(&mut game, slot, slot as f32 * 6.0, -8.0);
    }
    game.shells[0].age = 2.0;
    assert_eq!(wires(&game), 1);
}

fn wires(game: &Game) -> usize {
    game.marks()
        .iter()
        .filter(|m| matches!(m, Mark::Line { ink: Ink::Wire, .. }))
        .count()
}

#[test]
fn a_prism_shell_throws_two_shards_off_every_bounce() {
    let c = catalog();
    let mut game = room();
    game.load_shell(0, &c, "prism_shell");
    // Without drag one shot lives to use every bounce it has.
    game.tunables.flight_drag = 0.0;
    fire(&mut game, 1.0, -0.2);
    let mut bounces = 0;
    let mut thrown = 0;
    let mut before = 0;
    for _ in 0..600 {
        let events = step(&mut game, Input::default());
        bounces += events
            .iter()
            .filter(|e| matches!(e, Event::Bounced { .. }))
            .count();
        let now = game.world.shards.len();
        thrown += now.saturating_sub(before);
        before = now;
    }
    assert!(bounces > 1, "{bounces}");
    assert_eq!(thrown, 2 * bounces);
}

#[test]
fn a_prism_shell_splits_off_what_it_hits() {
    let c = catalog();
    let mut game = room();
    game.load_shell(0, &c, "prism_shell");
    place(&mut game, &c, "stone_boulder", 4.0, 8.0);
    fire(&mut game, 1.0, 0.0);
    for _ in 0..60 {
        step(&mut game, Input::default());
        if !game.world.shards.is_empty() {
            assert_eq!(game.shells[0].bounces, 0, "split before any wall");
            assert_eq!(game.world.shards.len(), 2);
            return;
        }
    }
    panic!("no split");
}

#[test]
fn a_resting_vortex_gathers_loose_things() {
    let c = catalog();
    let gap = |id: &str| {
        let mut game = room();
        game.load_shell(0, &c, id);
        let boulder = place(&mut game, &c, "stone_boulder", 4.0, 0.0);
        rest(&mut game, 0, 0.0, 0.0);
        run(&mut game, 1.0);
        body(&game, boulder).unwrap().pos.length()
    };
    assert!((gap("kinetic_standard") - 4.0).abs() < 1e-3);
    assert!(gap("vortex_shell") < 2.5);
}

#[test]
fn an_arc_shell_bends_the_way_you_were_skating() {
    let c = catalog();
    let drift = |id: &str, speed: f32| {
        let mut game = room();
        game.load_shell(0, &c, id);
        game.player.vel = Vec2::new(speed, 0.0);
        fire(&mut game, 0.0, -1.0);
        let start = game.shells[0].pos.x;
        run(&mut game, 0.35);
        game.shells[0].pos.x - start
    };
    assert!(drift("kinetic_standard", 10.0).abs() < 1e-3);
    assert!(drift("arc_shell", 10.0) > 1.0);
    assert!(drift("arc_shell", -10.0) < -1.0);
    assert!(drift("arc_shell", 0.0).abs() < 1e-3);
}

#[test]
fn curved_recall_swings_towards_the_skaters_movement() {
    let c = catalog();
    let halfway = |curved: bool| {
        let mut game = room();
        if curved {
            game.load_shell(0, &c, "curved_shell");
        }
        rest(&mut game, 0, 0.0, -10.0);
        rest(&mut game, 1, -6.0, -10.0);
        let drift = Input {
            move_dir: Vec2::X,
            ..Input::default()
        };
        step(
            &mut game,
            Input {
                recall_released: true,
                ..drift
            },
        );
        for _ in 0..25 {
            step(&mut game, drift);
        }
        (game.shells[0].pos.x, game.shells[1].pos.x)
    };
    let (plain, curved) = (halfway(false), halfway(true));
    assert!(curved.0 > plain.0 + 0.5, "{plain:?} vs {curved:?}");
    assert_eq!(curved.1, plain.1, "the other shell comes straight back");
}

#[test]
fn superheated_bounce_speeds_up_and_sharpens_the_first_bounce_only() {
    let c = catalog();
    let mut game = room();
    game.add_mod(&c, "superheated_bounce");
    // Straight back and forth between two walls.
    fire(&mut game, 1.0, 0.0);
    let mut speeds = Vec::new();
    for _ in 0..400 {
        for event in step(&mut game, Input::default()) {
            if let Event::Bounced { speed, .. } = event {
                speeds.push((speed, game.shells[0].vel.length()));
                assert_eq!(game.shells[0].power(), 2.0);
            }
        }
    }
    assert!(speeds[0].1 > speeds[0].0 * 1.2, "{speeds:?}");
    assert!(speeds[1..].iter().all(|&(at, now)| now <= at + 1e-3));
}

/// Steps from recall until the shell is caught, tapping dash `early` steps before the end.
fn catch_with_tap(c: &Catalog, modded: bool, early: Option<u32>, arrival: u32) -> (u32, bool) {
    let mut game = room();
    if modded {
        game.add_mod(c, "wide_catch");
    }
    rest(&mut game, 0, 0.0, -10.0);
    recall(&mut game);
    let mut perfect = false;
    let mut caught = None;
    for i in 0..200 {
        let input = Input {
            dash: early.is_some_and(|e| i + e == arrival),
            ..Input::default()
        };
        let events = step(&mut game, input);
        perfect |= events
            .iter()
            .any(|e| matches!(e, Event::PerfectCatch { .. }));
        if events.iter().any(|e| matches!(e, Event::Caught { .. })) {
            caught = Some(i);
            break;
        }
    }
    if modded {
        assert!(game.player.boost > 0.0, "the catch gives a burst of speed");
    }
    (caught.unwrap(), perfect)
}

#[test]
fn wide_catch_forgives_an_early_tap() {
    let c = catalog();
    let (arrival, perfect) = catch_with_tap(&c, false, None, 0);
    assert!(!perfect);
    let early = Some((0.21 * STEP_HZ) as u32);
    assert!(!catch_with_tap(&c, false, early, arrival).1);
    assert!(catch_with_tap(&c, true, early, arrival).1);
}

#[test]
fn a_catch_shockwave_shoves_and_swats() {
    let c = catalog();
    let mut game = room();
    game.add_mod(&c, "catch_shockwave");
    let boulder = place(&mut game, &c, "stone_boulder", -2.5, 8.0);
    game.world
        .shots
        .push(sim::world::Shot::new(Vec2::new(2.0, 7.0), Vec2::ZERO));
    rest(&mut game, 0, 0.0, -6.0);
    recall(&mut game);
    run(&mut game, 0.8);
    assert!(body(&game, boulder).unwrap().pos.x < -2.7);
    assert!(game.world.shots.is_empty());
}

#[test]
fn every_body_keeps_its_tags() {
    let c = catalog();
    let mut game = room();
    let boulder = place(&mut game, &c, "stone_boulder", 0.0, 0.0);
    let tags: Vec<Tag> = body(&game, boulder).unwrap().tags.iter().collect();
    assert_eq!(tags, [Tag::Bouncy, Tag::Movable, Tag::Heavy]);
}

/// Watches a pedestal for one loop and reports whether its item's effect ever showed.
fn shows(c: &Catalog, id: &str, mut seen: impl FnMut(&Game, &[Event]) -> bool) {
    let mut pedestal = Pedestal::shell(c, id)
        .or_else(|| Pedestal::modifier(c, id))
        .unwrap_or_else(|| panic!("no pedestal for `{id}`"));
    let mut shown = false;
    for _ in 0..(4.0 * STEP_HZ) as u32 {
        pedestal.step(DT);
        shown |= seen(pedestal.game(), pedestal.events());
    }
    assert!(shown, "`{id}` never showed what it does");
}

fn has_ring(marks: &[Mark], wanted: Ink) -> bool {
    marks
        .iter()
        .any(|m| matches!(m, Mark::Ring { ink, .. } if *ink == wanted))
}

#[test]
fn every_pedestal_demonstrates_its_item() {
    let c = catalog();
    shows(&c, "kinetic_standard", |_, e| {
        e.iter().any(|e| matches!(e, Event::Bounced { .. }))
    });
    shows(&c, "heavy_slug", |g, _| {
        g.world
            .bodies()
            .any(|b| b.pos.length() > 1.0 && b.vel != Vec2::ZERO)
    });
    shows(&c, "tether_shell", |g, e| {
        let cut = e.iter().any(|e| matches!(e, Event::Struck { .. }));
        cut && g
            .marks()
            .iter()
            .any(|m| matches!(m, Mark::Line { ink: Ink::Wire, .. }))
    });
    shows(&c, "prism_shell", |g, _| g.world.shards.len() == 2);
    shows(&c, "vortex_shell", |g, _| {
        has_ring(&g.marks(), Ink::Field) && g.world.bodies().any(|b| b.vel.length() > 1.0)
    });
    // Fired straight up from x = -2, so any sideways travel before a bounce is the curve.
    shows(&c, "arc_shell", |g, _| {
        let s = &g.shells[0];
        s.state == ShellState::Flying && s.bounces == 0 && s.pos.x > -1.2
    });
    shows(&c, "curved_shell", |g, _| {
        g.shells.iter().any(|s| s.drift.length() > 1.0)
    });
    shows(&c, "superheated_bounce", |g, _| {
        g.shells.iter().any(|s| s.heat > 0.0)
    });
    let mut caught_perfectly = false;
    shows(&c, "wide_catch", |g, e| {
        caught_perfectly |= e.iter().any(|e| matches!(e, Event::PerfectCatch { .. }));
        caught_perfectly && g.player.boost > 0.0
    });
    shows(&c, "catch_shockwave", |g, _| {
        has_ring(&g.marks(), Ink::Shimmer)
    });

    for def in &c.content.shells {
        assert!(Pedestal::shell(&c, &def.id).is_some(), "{}", def.id);
    }
    for def in &c.content.mods {
        assert!(Pedestal::modifier(&c, &def.id).is_some(), "{}", def.id);
    }
    assert!(Pedestal::shell(&c, "nope").is_none());
}

#[test]
fn smoke_run_and_pedestals_stay_sound() {
    let c = catalog();
    for shape in &c.content.shapes {
        sim::script::smoke_run(&c, shape, 7200).unwrap();
    }
    sim::script::smoke_pedestals(&c, 2400).unwrap();
}

#[test]
fn the_practice_clearing_has_everything_and_keeps_foes_off_the_entrance() {
    let c = catalog();
    let shape = c
        .content
        .shapes
        .iter()
        .find(|s| s.id == "wide_basin")
        .unwrap();
    let mut game = Game::from_shape(shape);
    sim::practice::lay_out(&mut game, &c);
    let entrance = Vec2::from(shape.entrance);
    for def in c.content.hazards.iter().chain(&c.content.enemies) {
        let count = game.world.bodies().filter(|b| *b.kind == *def.id).count();
        assert_eq!(count, def.cluster as usize, "{}", def.id);
    }
    for body in game.world.bodies() {
        if body.foe {
            let gap = body.pos.distance(entrance);
            assert!(gap >= 9.0, "{} is {gap} from the entrance", body.kind);
        }
        if !body.floor && body.half_length == 0.0 {
            assert!(game.arena.is_free(body.pos, body.radius), "{}", body.kind);
        }
    }
    let events = run(&mut game, 1.0);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Destroyed { .. } | Event::Fell { .. })),
        "nothing breaks on its own: {events:?}"
    );
}

/// Dropping in a file that reuses a behaviour is all it takes to add content.
#[test]
fn new_files_need_no_code() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("extra-content");
    // A file dropped from the game since the last run must not linger in the copy.
    let _ = std::fs::remove_dir_all(&root);
    for folder in [
        "regions", "shapes", "stamps", "shells", "mods", "hazards", "enemies", "wardens",
    ] {
        let to = root.join(folder);
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(content_root().join(folder)).unwrap() {
            let path = entry.unwrap().path();
            std::fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::write(
        root.join("shells/zz_pebble_shot.ron"),
        r##"(id: "pebble_shot", name: "Pebble Shot", behavior_id: "kinetic_standard",
            tags: [bouncy], speed_scale: 1.2, damage: 1.0, mass: 0.5, max_bounces: 6,
            color: Some("#88FF88"))"##,
    )
    .unwrap();
    let c = Catalog::load(&root).unwrap_or_else(|e| panic!("{e:#?}"));
    let mut game = room();
    assert!(game.load_shell(0, &c, "pebble_shot"));
    assert_eq!(game.shells[0].stats.max_bounces, 6);
    assert!(Pedestal::shell(&c, "pebble_shot").is_some());
    let fired = fire(&mut game, 0.0, -1.0);
    assert!(fired.iter().any(|e| matches!(e, Event::Fired { .. })));
    assert!(game.shells[0].vel.length() > shell::LAUNCH_SPEED);
    assert!(game.player.pos.distance(Vec2::new(0.0, 8.0)) < player::RADIUS);
}

#[test]
fn cover_stops_enemy_shots_and_the_telegraph_shows_it() {
    let c = catalog();
    let mut game = room();
    game.player.invuln = 0.0;
    place(&mut game, &c, "stone_sentinel", 0.0, -6.0);
    place(&mut game, &c, "stone_boulder", 0.0, 2.0);
    let mut line_end = None;
    let mut hit = false;
    // Check the opening volley while the sentinel is still lined up behind the boulder.
    for _ in 0..(2.2 * STEP_HZ) as u32 {
        let events = step(&mut game, Input::default());
        hit |= events.iter().any(|e| matches!(e, Event::PlayerHit { .. }));
        // The middle of the three lanes is the one aimed at the skater.
        if let Some(&(_, end)) = lanes(&game).get(1) {
            line_end = Some(end.y);
        }
    }
    assert!(!hit, "the boulder is in the way");
    let end = line_end.expect("the sentinel still aims");
    assert!(
        end < 1.5,
        "the line should stop at the boulder, not at {end}"
    );
}

#[test]
fn walkers_go_round_a_chasm_but_a_knock_sends_them_in() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "chasm", 0.0, 0.0);
    let crab = place(&mut game, &c, "shield_crab", 0.0, -5.0);
    let bot = place(&mut game, &c, "pebble_bot", 0.5, -6.5);
    let events = run(&mut game, 5.0);
    assert!(
        !events.iter().any(|e| matches!(e, Event::Fell { .. })),
        "they walked in: {events:?}"
    );
    for uid in [crab, bot] {
        let y = body(&game, uid).unwrap().pos.y;
        assert!(
            y > 2.0,
            "should have walked round to the skater, is at y = {y}"
        );
    }
    // Towards the pit from wherever it got to.
    let towards = -body(&game, crab).unwrap().pos.normalize();
    game.world.apply_force(crab, towards * 80.0);
    let events = run(&mut game, 1.0);
    assert!(events.iter().any(|e| matches!(e, Event::Fell { .. })));
    assert!(body(&game, crab).is_none());
}

#[test]
fn the_preview_lights_over_a_vent_and_bends_with_curved_recall() {
    let c = catalog();
    let mut game = room();
    rest(&mut game, 0, 0.0, -8.0);
    let line = |game: &Game| game.recall_preview().next().unwrap();
    assert!(!line(&game).hot);
    place(&mut game, &c, "thermal_vent", 0.0, 0.0);
    assert!(
        line(&game).hot,
        "recalling through a vent charges the shell"
    );

    game.load_shell(0, &c, "curved_shell");
    rest(&mut game, 1, -6.0, -8.0);
    game.player.vel = Vec2::X * 10.0;
    let path = line(&game).path;
    let widest = path.iter().fold(0.0f32, |w, p| w.max(p.x));
    assert!(widest > 0.5, "the preview should swing out: {widest}");
    assert_eq!(path.last(), Some(&game.player.pos));
    let other = game.recall_preview().nth(1).unwrap().path;
    assert_eq!(other.len(), 2, "only the curved shell bends");
}

#[test]
fn prism_shards_carry_a_superheat() {
    let c = catalog();
    let mut game = room();
    game.load_shell(0, &c, "prism_shell");
    game.add_mod(&c, "superheated_bounce");
    fire(&mut game, 1.0, 0.0);
    for _ in 0..200 {
        step(&mut game, Input::default());
        if let Some(shard) = game.world.shards.first() {
            assert_eq!(shard.damage, 2.0);
            return;
        }
    }
    panic!("no split");
}

#[test]
fn a_beam_slices_shots() {
    let mut game = room();
    let mut events = Vec::new();
    let shot = sim::world::Shot::new(Vec2::new(0.0, 0.0), Vec2::ZERO);
    game.world.shots.push(shot);
    game.world
        .slice_shots(Vec2::new(-3.0, 0.1), Vec2::new(3.0, 0.1), 0.1, &mut events);
    assert!(game.world.shots.is_empty());
    assert!(matches!(events[..], [Event::ShotBroken { .. }]));
}

#[test]
fn a_refill_keeps_clear_of_the_skater_and_leaves_pickups() {
    let c = catalog();
    let shape = c.content.shapes.iter().find(|s| s.id == "wide_basin");
    let shape = shape.unwrap();
    // Stand where each foe starts, in turn.
    for at in [(9.0, -1.0), (-10.0, -6.0), (-3.0, -3.0), (0.0, -9.0)] {
        let mut game = Game::from_shape(shape);
        game.player.pos = Vec2::from(at);
        game.world.pickups.push(sim::world::Pickup {
            pos: Vec2::new(0.0, 5.0),
            left: 8.0,
        });
        let mut refill = sim::practice::Refill::default();
        assert!(!refill.step(&mut game, &c, DT, true));
        let refilled = (0..(4.0 * STEP_HZ) as u32).any(|_| refill.step(&mut game, &c, DT, false));
        assert!(refilled);
        assert_eq!(game.world.pickups.len(), 1);
        for body in game.world.bodies() {
            let gap = body.pos.distance(game.player.pos);
            assert!(
                gap > 4.0,
                "{} is {gap} from the skater at {at:?}",
                body.kind
            );
        }
    }
}

#[test]
fn falls_and_hits_leave_something_to_see() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "chasm", 0.0, 0.0);
    let boulder = place(&mut game, &c, "stone_boulder", 0.0, -4.0);
    game.world.apply_force(boulder, Vec2::Y * 60.0);
    let fell = (0..200).any(|_| {
        step(&mut game, Input::default())
            .iter()
            .any(|e| matches!(e, Event::Fell { .. }))
    });
    assert!(fell && has_ring(&game.marks(), Ink::Shimmer));

    game.player.invuln = 0.0;
    let near = game.player.pos - Vec2::Y;
    game.world
        .shots
        .push(sim::world::Shot::new(near, Vec2::Y * 10.0));
    let events = run(&mut game, 0.1);
    assert!(events.iter().any(|e| matches!(e, Event::PlayerHit { .. })));
    assert!(has_ring(&game.marks(), Ink::Warning));
}

/// Steps until a heron has fired, returning the two legs it committed to.
fn watch_heron(game: &mut Game) -> [(Vec2, Vec2); 2] {
    let (shown, _) = watch_attack(game);
    shown.try_into().expect("a bank shows both legs")
}

#[test]
fn a_heron_banks_round_a_pillar_down_the_legs_it_showed() {
    let c = catalog();
    let mut game = room();
    game.arena.pillars.push((Vec2::new(0.0, 2.0), 1.2));
    game.arena.walls.push(WallSeg::new(
        Vec2::new(7.0, -8.0),
        Vec2::new(7.0, 12.0),
        WallKind::Stone,
    ));
    place(&mut game, &c, "bankshot_heron", 0.0, -5.0);
    let [first, second] = watch_heron(&mut game);
    assert_eq!(first.1, second.0);
    let shot = game.world.shots[0];
    assert!((first.1 - first.0).angle_to(shot.vel).abs() < 0.01);
    let (mut turns, mut hit) = (0, false);
    for _ in 0..(5.0 * STEP_HZ) as u32 {
        for event in step(&mut game, Input::default()) {
            match event {
                Event::ShotTurned { pos, converted } => {
                    assert!(!converted);
                    assert!(pos.distance(first.1) < 0.1, "{pos} vs {}", first.1);
                    turns += 1;
                }
                Event::PlayerHit { .. } => hit = true,
                _ => {}
            }
        }
        if let Some(s) = game.world.shots.first() {
            assert!(!s.friendly);
            assert!((s.vel.length() - 11.0).abs() < 0.01);
        }
        if hit {
            break;
        }
        game.player.invuln = 0.0;
    }
    assert_eq!(turns, 1);
    assert!(hit, "a skater who stands still is caught");
}

#[test]
fn only_the_marked_shot_banks() {
    let mut game = room();
    game.world
        .shots
        .push(Shot::new(Vec2::new(-15.0, 0.0), Vec2::new(-11.0, 0.0)));
    let events = run(&mut game, 1.0);
    assert!(game.world.shots.is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::ShotTurned { .. })));

    // Marked, it comes off that wall once and the next one absorbs it.
    let mut shot = Shot::new(Vec2::new(-15.0, 0.0), Vec2::new(-11.0, 0.0));
    shot.bank = Some(Vec2::new(-19.78, 0.0));
    game.world.shots.push(shot);
    let events = run(&mut game, 1.0);
    assert_eq!(game.world.shots.len(), 1);
    assert!(!game.world.shots[0].friendly && game.world.shots[0].vel.x > 0.0);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::ShotTurned { .. }))
            .count(),
        1
    );
    run(&mut game, 4.0);
    assert!(game.world.shots.is_empty());
}

#[test]
fn a_bank_needs_two_real_legs_off_the_middle_of_a_wall() {
    let arena = room().arena;
    let target = Vec2::new(0.0, 8.0);
    // Hard against the west wall, that wall is no use but another is.
    let from = Vec2::new(-19.0, 0.0);
    let route = sim::bank::find(&arena, &[], from, 0.7, target, None).expect("some wall serves");
    assert!(route.muzzle.distance(route.strike) >= 2.0);
    assert!(route.strike.distance(target) >= 2.0);
    let west = route.strike.x < -19.0;
    assert!(!west, "struck {}", route.strike);
    // Every strike keeps clear of the corners.
    for corner in &arena.boundary {
        assert!(route.strike.distance(*corner) > 0.6);
    }
}

#[test]
fn a_heron_with_no_wall_to_bank_off_keeps_moving_and_shoots_straight() {
    let c = catalog();
    let mut game = room();
    // Every wall is too far from the skater to be on screen.
    for corner in &mut game.arena.boundary {
        *corner *= 3.0;
    }
    game.player.pos = Vec2::ZERO;
    let bird = place(&mut game, &c, "bankshot_heron", 0.0, -5.0);
    let start = game.world.get(bird).unwrap().body.pos;
    run(&mut game, 2.0);
    let moved = game.world.get(bird).unwrap().body.pos.distance(start);
    assert!(moved > 1.0, "moved {moved}");

    let (shown, _) = watch_attack(&mut game);
    let [(from, to)] = shown.try_into().expect("one straight lane");
    let shot = game.world.shots[0];
    assert!(shot.bank.is_none());
    assert!((to - from).angle_to(shot.vel).abs() < 0.01);
    let mut hit = false;
    for _ in 0..(2.0 * STEP_HZ) as u32 {
        game.player.invuln = 0.0;
        hit |= step(&mut game, Input::default())
            .iter()
            .any(|e| matches!(e, Event::PlayerHit { .. }));
    }
    assert!(hit, "a skater who stands still is caught");
}

#[test]
fn a_heron_with_no_route_holds_its_fire() {
    let c = catalog();
    let mut game = room();
    // A ring of pillars shuts the skater in.
    for i in 0..16 {
        let spoke = Vec2::from_angle(i as f32 / 16.0 * std::f32::consts::TAU);
        game.arena
            .pillars
            .push((game.player.pos + spoke * 4.0, 0.9));
    }
    place(&mut game, &c, "bankshot_heron", 0.0, -8.0);
    let events = run(&mut game, 8.0);
    assert!(!events.iter().any(|e| matches!(e, Event::Attacked { .. })));
    assert!(game.world.shots.is_empty());
}

#[test]
fn each_newcomer_first_appears_alone_among_swarmers_and_one_to_a_room() {
    let c = catalog();
    for (newcomer, debut) in [("bankshot_heron", 3), ("kiln_beetle", 6)] {
        for seed in 0..60 {
            for depth in [3, 6, 8, 13] {
                let plan = sim::worldgen::generate(&c, seed, 0, depth, true, &Default::default());
                let count = plan.spawns.iter().filter(|s| s.0 == newcomer).count();
                assert!(count <= 1, "seed {seed} depth {depth}");
                if depth < debut {
                    assert_eq!(count, 0, "seed {seed}");
                }
                if depth != debut {
                    continue;
                }
                assert_eq!(count, 1, "seed {seed}");
                for (id, ..) in &plan.spawns {
                    if let Some((def, true)) = c.entity_def(id) {
                        assert!(
                            id == newcomer || def.role == sim::content::Role::Swarm,
                            "seed {seed}: {id}"
                        );
                    }
                }
            }
        }
    }
}

fn pots(game: &Game) -> Vec<(u32, Vec2)> {
    game.world
        .bodies()
        .filter(|b| &*b.kind == "kiln_pot")
        .map(|b| (b.uid, b.pos))
        .collect()
}

/// A beetle stepped until it starts to tip, and the spot it marked.
fn tipping(game: &mut Game, c: &Catalog) -> (u32, Vec2) {
    let beetle = place(game, c, "kiln_beetle", 0.0, -2.0);
    for _ in 0..(8.0 * STEP_HZ) as u32 {
        let events = step(game, Input::default());
        if events.iter().any(|e| matches!(e, Event::Committed { .. })) {
            let spot = game.marks().iter().find_map(|m| match *m {
                Mark::Ring { center, .. } => Some(center),
                _ => None,
            });
            return (beetle, spot.expect("it marks the spot"));
        }
    }
    panic!("it never tipped");
}

#[test]
fn a_pot_lands_on_its_mark_and_goes_off_a_moment_later() {
    let c = catalog();
    let mut game = room();
    let (_, spot) = tipping(&mut game, &c);
    assert!(spot.distance(game.player.pos) < 0.1);
    game.player.invuln = 0.0;
    let events = run(&mut game, 0.85);
    assert_eq!(pots(&game).len(), 1);
    assert!(pots(&game)[0].1.distance(spot) < 0.01);
    assert!(!events.iter().any(|e| matches!(e, Event::PlayerHit { .. })));
    let events = run(&mut game, 1.3);
    assert!(events.iter().any(|e| matches!(e, Event::Blast { .. })));
    assert!(events.iter().any(|e| matches!(e, Event::PlayerHit { .. })));
    assert!(pots(&game).is_empty());
}

#[test]
fn a_blow_during_the_tip_keeps_the_pot_back() {
    let c = catalog();
    let mut game = room();
    let (beetle, _) = tipping(&mut game, &c);
    blow_from(&mut game, beetle, Vec2::Y);
    assert!(game.marks().iter().all(|m| !matches!(m, Mark::Ring { .. })));
    let events = run(&mut game, 2.0);
    assert!(pots(&game).is_empty());
    assert!(!events.iter().any(|e| matches!(e, Event::Blast { .. })));
}

#[test]
fn a_broken_or_orphaned_pot_never_goes_off() {
    let c = catalog();
    for kill_owner in [false, true] {
        let mut game = room();
        // Something else alive, so that the room does not clear.
        place(&mut game, &c, "stone_sentinel", 15.0, -15.0);
        let (beetle, _) = tipping(&mut game, &c);
        run(&mut game, 0.85);
        let (pot, _) = pots(&game)[0];
        if kill_owner {
            blow_from(&mut game, beetle, Vec2::Y);
            blow_from(&mut game, beetle, Vec2::Y);
        } else {
            blow_from(&mut game, pot, Vec2::Y);
        }
        let events = run(&mut game, 1.5);
        assert!(pots(&game).is_empty(), "owner killed: {kill_owner}");
        assert!(!events.iter().any(|e| matches!(e, Event::Blast { .. })));
    }
}

#[test]
fn a_pot_left_on_the_floor_is_cleared_with_the_room() {
    let c = catalog();
    let mut game = room();
    let (beetle, _) = tipping(&mut game, &c);
    run(&mut game, 0.85);
    blow_from(&mut game, beetle, Vec2::Y);
    blow_from(&mut game, beetle, Vec2::Y);
    let events = run(&mut game, 0.1);
    assert!(events.iter().any(|e| matches!(e, Event::RoomCleared)));
    assert!(pots(&game).is_empty());
    assert!(
        !game.marks().iter().any(|m| matches!(
            m,
            Mark::Ring {
                ink: Ink::Warning,
                ..
            }
        )),
        "a ghost warning is left"
    );
}

#[test]
fn a_returning_shell_breaks_the_pot_and_hits_the_beetle_behind_it() {
    let c = catalog();
    let mut game = room();
    let (beetle, spot) = tipping(&mut game, &c);
    run(&mut game, 0.85);
    let (pot, _) = pots(&game)[0];
    let behind = body(&game, beetle).expect("alive").pos;
    // A shell at rest beyond the beetle comes home through it and the pot.
    let past = behind + (behind - spot).normalize() * 2.0;
    rest(&mut game, 0, past.x, past.y);
    recall(&mut game);
    run(&mut game, 0.6);
    assert!(body(&game, pot).is_none());
    assert_eq!(body(&game, beetle).map(|b| b.health), Some(1.0));
}

/// Both bells, the elder first.
fn twins(game: &mut Game, c: &Catalog) -> [u32; 2] {
    [-4.0, 4.0].map(|x| place(game, c, "twin_pendulums", x, -4.0))
}

/// Runs `secs`, listing who attacked and when.
fn attacks(game: &mut Game, secs: f32) -> Vec<(f32, u32)> {
    let mut fired = Vec::new();
    for i in 0..(secs * STEP_HZ as f32) as u32 {
        for event in step(game, Input::default()) {
            if let Event::Attacked { uid, .. } = event {
                fired.push((i as f32 * DT, uid));
            }
        }
    }
    fired
}

/// Steps until both bells are holding the ends of their lane.
fn holding(game: &mut Game) -> Vec<Vec2> {
    for _ in 0..(20.0 * STEP_HZ) as u32 {
        step(game, Input::default());
        let arcs = game
            .marks()
            .iter()
            .filter(|m| matches!(m, Mark::Arc { bright: true, .. }))
            .count();
        if arcs == 2 {
            run(game, 0.3);
            return game.world.bodies().map(|b| b.pos).collect();
        }
    }
    panic!("they never held");
}

#[test]
fn the_twins_burst_in_turn() {
    let c = catalog();
    let mut game = room();
    let [elder, younger] = twins(&mut game, &c);
    let order: Vec<u32> = attacks(&mut game, 8.0).iter().map(|a| a.1).collect();
    assert_eq!(order[..4], [elder, younger, elder, younger]);
}

#[test]
fn one_returning_shell_through_both_holding_twins_silences_them() {
    let c = catalog();
    let mut game = room();
    let [elder, younger] = twins(&mut game, &c);
    let ends = holding(&mut game);
    let [a, b] = [ends[0], ends[1]];
    assert!(a.distance(b) > 5.0);
    assert!(game.arena.sweep(a, b - a, 1.0).is_none());
    // The shell lies beyond one, the skater stands beyond the other.
    let along = (b - a).normalize();
    game.player.pos = a - along * 3.0;
    game.player.prev_pos = game.player.pos;
    let beyond = b + along * 3.0;
    rest(&mut game, 0, beyond.x, beyond.y);
    let mut events = recall(&mut game);
    events.extend(run(&mut game, 0.6));
    for uid in [elder, younger] {
        assert_eq!(body(&game, uid).map(|b| b.health), Some(12.0));
    }
    let paid = events.iter().filter(|e| matches!(e, Event::Smash { .. }));
    assert_eq!(paid.count(), 1);
    // Silent for the second, and the next exchange is lost: nothing for well over that.
    assert!(attacks(&mut game, 3.0).is_empty());
    assert!(!attacks(&mut game, 3.0).is_empty());
}

#[test]
fn a_lone_twin_goes_to_its_partners_base_and_fires_the_fan_it_shows() {
    let c = catalog();
    let mut game = room();
    let [elder, younger] = twins(&mut game, &c);
    run(&mut game, 0.5);
    let base = body(&game, younger).expect("alive").pos;
    for _ in 0..13 {
        blow_from(&mut game, younger, Vec2::Y);
    }
    let (shown, events) = watch_attack(&mut game);
    assert_eq!(shown.len(), 5);
    assert!(shots_follow(&game, &shown));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Attacked { uid, .. } if *uid == elder))
    );
    // Towards the base, but not on top of it.
    let at = body(&game, elder).expect("alive").pos;
    assert!(
        (2.5..5.5).contains(&at.distance(base)),
        "at {at}, base {base}"
    );
}

#[test]
fn a_revived_twin_lets_the_pair_start_its_rhythm_over() {
    let c = catalog();
    for downed in [0, 1] {
        let mut game = room();
        let pair = twins(&mut game, &c);
        run(&mut game, 0.5);
        for _ in 0..13 {
            blow_from(&mut game, pair[downed], Vec2::Y);
        }
        for _ in 0..(5.0 * STEP_HZ) as u32 {
            step(&mut game, Input::default());
            if body(&game, pair[downed]).is_some() {
                break;
            }
        }
        assert_eq!(body(&game, pair[downed]).map(|b| b.health), Some(13.0));
        let fired = attacks(&mut game, 5.0);
        assert!(fired[0].0 > 1.5, "{downed}: fired at {}", fired[0].0);
        assert_eq!(fired[0].1, pair[0], "{downed}");
        assert_eq!(fired[1].1, pair[1], "{downed}");
    }
}

fn weaver_panel(game: &Game) -> Vec2 {
    game.world
        .bodies()
        .find(|b| &*b.kind == "weaver_mirror")
        .map(|b| b.pos)
        .expect("it stands a panel")
}

/// Stands the skater past the panel from the Weaver, so that the middle bolt meets it.
fn line_up(game: &mut Game, weaver: u32) {
    let panel = weaver_panel(game);
    let from = body(game, weaver).expect("alive").pos;
    game.player.pos = panel + (panel - from).normalize() * 3.0;
    game.player.prev_pos = game.player.pos;
}

#[test]
fn a_bolt_sent_back_off_its_own_panel_grounds_the_weaver() {
    let c = catalog();
    let mut game = room();
    let weaver = place(&mut game, &c, "prism_weaver", 4.5, -8.0);
    step(&mut game, Input::default());
    step(&mut game, Input::default());
    // Line up while it aims, then hold still.
    let mut shown = false;
    for _ in 0..(8.0 * STEP_HZ) as u32 {
        if !lanes(&game).is_empty() {
            let way_back = game
                .marks()
                .iter()
                .any(|m| matches!(m, Mark::Return { .. }));
            shown |= way_back;
            if !way_back {
                line_up(&mut game, weaver);
            }
        }
        let events = step(&mut game, Input::default());
        if events.iter().any(|e| matches!(e, Event::Attacked { .. })) {
            break;
        }
    }
    assert!(shown, "the way back is shown once the aim locks");
    let health = body(&game, weaver).expect("alive").health;
    let mut grounded = false;
    for _ in 0..(1.5 * STEP_HZ) as u32 {
        step(&mut game, Input::default());
        grounded |= game.world.get(weaver).expect("alive").mind.poise().set_down;
    }
    assert!(body(&game, weaver).expect("alive").health < health);
    assert!(grounded);
}

#[test]
fn a_turned_shot_bites_a_mirrored_foe_but_bounces_off_a_panel() {
    let c = catalog();
    let mut game = room();
    let weaver = place(&mut game, &c, "prism_weaver", 0.0, -6.0);
    let health = body(&game, weaver).expect("alive").health;
    let mut shot = Shot::new(Vec2::new(0.0, -1.0), Vec2::new(0.0, -11.0));
    shot.friendly = true;
    game.world.shots.push(shot);
    run(&mut game, 0.6);
    assert_eq!(body(&game, weaver).map(|b| b.health), Some(health - 1.0));

    // A hostile one is still turned away by it.
    let at = body(&game, weaver).expect("alive").pos;
    game.world.shots.clear();
    game.world
        .shots
        .push(Shot::new(at + Vec2::new(0.0, 4.0), Vec2::new(0.0, -11.0)));
    let events = run(&mut game, 0.4);
    assert!(events.iter().any(|e| matches!(
        e,
        Event::ShotTurned {
            converted: true,
            ..
        }
    )));
}

#[test]
fn a_wounded_weaver_moves_its_panel_between_sockets_and_fires_no_ring() {
    let c = catalog();
    let mut game = room();
    let weaver = place(&mut game, &c, "prism_weaver", 4.5, -8.0);
    for _ in 0..10 {
        blow_from(&mut game, weaver, Vec2::Y);
    }
    step(&mut game, Input::default());
    step(&mut game, Input::default());
    let first = weaver_panel(&game);
    let (shown, _) = watch_attack(&mut game);
    assert_eq!(shown.len(), 9);
    assert!(game.world.shots.len() <= 9);
    assert_eq!(weaver_panel(&game), first, "it stays put while being used");
    run(&mut game, 1.0);
    assert!(weaver_panel(&game).distance(first) >= 6.0);
}

#[test]
fn challenge_speed_and_attack_timing_are_independent() {
    use sim::modes::{ChallengeSeal, SealSet};

    let catalog = catalog();
    let mut standard = room();
    let mut movement = room();
    movement.world.seals = SealSet::single(ChallengeSeal::EnemySpeed);
    let at = Vec2::new(0.0, -3.0);
    for game in [&mut standard, &mut movement] {
        place(game, &catalog, "pebble_bot", at.x, at.y);
        run(game, 0.35);
    }
    let distance = |game: &Game| game.world.bodies().next().unwrap().pos.distance(at);
    assert!(distance(&movement) > distance(&standard) * 1.2);

    let first_volley = |seals| {
        let mut game = room();
        game.world.seals = seals;
        place(&mut game, &catalog, "stone_sentinel", 0.0, 0.0);
        let mut events = Vec::new();
        for tick in 1..=600 {
            game.step(&Input::default(), DT, &mut events);
            if !game.world.shots.is_empty() {
                return (tick, game);
            }
        }
        panic!("sentinel never fired");
    };
    let (baseline, _) = first_volley(SealSet::NONE);
    let (earlier, mut attacking) = first_volley(SealSet::from_key("FA+MB"));
    assert!(earlier < baseline);
    let initial = attacking.world.shots.len();
    run(&mut attacking, 0.19);
    assert_eq!(attacking.world.shots.len(), initial * 2);

    let (fastest, mut barrage) = first_volley(SealSet::from_key("FY+MY"));
    assert!(fastest < earlier);
    run(&mut barrage, 0.30);
    assert_eq!(barrage.world.shots.len(), initial * 4);
}

#[test]
fn fast_attacks_preserve_the_lancer_sweep() {
    use sim::modes::{ChallengeSeal, SealSet};

    let catalog = catalog();
    let sweep = |seals| {
        let mut game = room();
        game.world.seals = seals;
        let uid = place(&mut game, &catalog, "prism_lancer", 0.0, 0.0);
        let mut first: Option<Vec2> = None;
        let mut last = Vec2::ZERO;
        let mut ticks = 0;
        for _ in 0..600 {
            step(&mut game, Input::default());
            if game.world.lasers.iter().any(|beam| beam.hot) {
                last = body(&game, uid).unwrap().facing;
                first.get_or_insert(last);
                ticks += 1;
            } else if let Some(first) = first {
                return (ticks, first.angle_to(last).abs());
            }
        }
        panic!("lancer did not finish its sweep");
    };
    let (ticks, angle) = sweep(SealSet::NONE);
    let (fast_ticks, fast_angle) = sweep(SealSet::single(ChallengeSeal::FastAttacks));
    assert!(fast_ticks < ticks);
    assert!(angle > 0.2 && (fast_angle - angle).abs() < 0.04);
}

#[test]
fn challenge_catch_damage_waits_for_the_late_tap() {
    use sim::modes::{ChallengeSeal, SealSet};

    for perfect in [false, true] {
        let mut game = room();
        game.player.invuln = 0.0;
        game.world.seals = SealSet::single(ChallengeSeal::PerfectCatch);
        let at = game.player.pos + Vec2::X * 0.2;
        rest(&mut game, 0, at.x, at.y);
        assert!(recall(&mut game).contains(&Event::Caught { shell: 0 }));
        run(&mut game, 0.02);
        assert_eq!(game.player.petals, 3);
        if perfect {
            let events = step(
                &mut game,
                Input {
                    dash: true,
                    ..Input::default()
                },
            );
            assert!(events.contains(&Event::PerfectCatch { shell: 0 }));
        }
        let events = run(&mut game, 0.25);
        assert_eq!(game.player.petals, if perfect { 3 } else { 2 });
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::PlayerHit { .. }))
                .count(),
            usize::from(!perfect)
        );
    }
}

#[test]
fn higher_perfect_catch_tiers_shorten_the_grace_period() {
    for (code, petals) in [("PC", 3), ("PX", 3), ("PY", 2)] {
        let mut game = room();
        game.player.invuln = 0.0;
        game.world.seals = sim::modes::SealSet::from_key(code);
        let at = game.player.pos + Vec2::X * 0.2;
        rest(&mut game, 0, at.x, at.y);
        assert!(recall(&mut game).contains(&Event::Caught { shell: 0 }));
        for _ in 0..4 {
            step(&mut game, Input::default());
        }
        assert_eq!(game.player.petals, petals, "{code}");
    }
}

#[test]
fn challenge_hazards_hurt_but_player_shells_stay_safe() {
    use sim::modes::{ChallengeSeal, SealSet};

    let catalog = catalog();
    for seals in [SealSet::NONE, SealSet::single(ChallengeSeal::HazardDamage)] {
        let dangerous = !seals.is_empty();
        let mut game = room();
        game.world.seals = seals;
        game.player.invuln = 0.0;
        let pos = game.player.pos;
        rest(&mut game, 0, pos.x + 0.2, pos.y);
        recall(&mut game);
        run(&mut game, 0.15);
        assert_eq!(game.player.petals, 3);

        place(&mut game, &catalog, "stone_boulder", pos.x, pos.y);
        run(&mut game, DT);
        assert_eq!(game.player.petals, if dangerous { 2 } else { 3 });

        let mut game = room();
        game.world.seals = seals;
        game.player.invuln = 0.0;
        let mut shot = Shot::new(game.player.pos, Vec2::X);
        shot.friendly = true;
        game.world.shots.push(shot);
        run(&mut game, DT);
        assert_eq!(game.player.petals, if dangerous { 2 } else { 3 });
    }
}

/// A room in the telepathic style, with one shell thrown up the middle.
fn thrown() -> Game {
    let mut game = room();
    game.tunables.telepathy = true;
    fire(&mut game, 0.0, -1.0);
    game
}

#[test]
fn an_order_sends_the_one_shell_out_to_the_spot_pointed_at() {
    let mut game = thrown();
    run(&mut game, 0.3);
    let at = game.shells[0].pos;
    // Pointing is from the skater, at a spot square to the right of the shell.
    let spot = at + Vec2::X * 6.0 - game.player.pos;
    let events = fire(&mut game, spot.x, spot.y);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Ordered { perfect: false, .. }))
    );
    assert_eq!(game.shells.iter().filter(|s| s.is_out()).count(), 1);
    let shell = &game.shells[game.commanded().unwrap()];
    assert!(
        shell.vel.normalize().distance(Vec2::X) < 0.05,
        "{}",
        shell.vel
    );
    assert_eq!(game.orders, 2);
    for _ in 0..4 {
        run(&mut game, 0.15);
        fire(&mut game, 0.0, -1.0);
    }
    assert_eq!(game.orders, 0, "no more than it was thrown with");
}

#[test]
fn an_order_just_before_or_after_a_blow_is_free_and_stronger() {
    for early in [true, false] {
        let mut game = room();
        game.tunables.telepathy = true;
        // The near wall, so that it strikes at speed.
        fire(&mut game, 0.0, 1.0);
        let mut events = Vec::new();
        while game.shells[0].bounces == 0 {
            let near = game.shells[0].pos.y > 18.8;
            events.extend(step(
                &mut game,
                Input {
                    fire: early && near,
                    aim: Some(Vec2::X),
                    ..Input::default()
                },
            ));
            if events.iter().any(|e| matches!(e, Event::Ordered { .. })) {
                break;
            }
        }
        if !early {
            run(&mut game, 0.05);
            events.extend(fire(&mut game, 1.0, 0.0));
        } else {
            events.extend(run(&mut game, 0.05));
        }
        let perfect = events
            .iter()
            .filter(|e| matches!(e, Event::Ordered { perfect: true, .. }))
            .count();
        assert_eq!(perfect, 1, "early {early}");
        assert_eq!(game.orders, 3);
        assert_eq!(game.shells[game.commanded().unwrap()].power(), 2.0);
    }
}

#[test]
fn dashing_through_the_shell_reloads_it_charged() {
    let mut game = thrown();
    run(&mut game, 0.4);
    let index = game.commanded().unwrap();
    game.shells[index].pos = game.player.pos + Vec2::new(1.8, 0.0);
    game.shells[index].vel = Vec2::ZERO;
    let mut events = step(
        &mut game,
        Input {
            dash: true,
            move_dir: Vec2::X,
            ..Input::default()
        },
    );
    events.extend(run(&mut game, 0.3));
    let caught = |e: &&Event| matches!(e, Event::PerfectCatch { .. });
    assert_eq!(events.iter().filter(caught).count(), 1);
    assert!(game.shells[index].supercharged);
    assert!(game.next_shell().is_some());
}

#[test]
fn mashing_never_finds_the_moment() {
    let mut game = room();
    game.tunables.telepathy = true;
    let mut perfect = 0;
    for i in 0..2400 {
        let events = step(
            &mut game,
            Input {
                fire: i % 12 == 0,
                aim: Some(Vec2::from_angle(i as f32 * 0.01)),
                recall_released: i % 240 == 239,
                ..Input::default()
            },
        );
        perfect += events
            .iter()
            .filter(|e| matches!(e, Event::Ordered { perfect: true, .. }))
            .count();
    }
    assert!(perfect <= 10, "{perfect} in 20 s");
}
