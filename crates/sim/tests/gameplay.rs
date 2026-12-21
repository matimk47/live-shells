//! Shell, recall, catch and bounds rules, played through `Game::step`.

use glam::Vec2;
use sim::arena::Arena;
use sim::collision::point_in_polygon;
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::shell::ShellState;
use sim::tuning::{player, shell};

const DT: f32 = 1.0 / STEP_HZ as f32;

fn room(half: Vec2) -> Arena {
    Arena {
        boundary: vec![
            Vec2::new(-half.x, -half.y),
            Vec2::new(half.x, -half.y),
            Vec2::new(half.x, half.y),
            Vec2::new(-half.x, half.y),
        ],
        ..Arena::default()
    }
}

/// An open room with aim assist off, so shots go exactly where aimed.
fn game() -> Game {
    let mut game = Game::new(room(Vec2::new(16.0, 12.0)), Vec2::ZERO);
    game.set_clip_size(3);
    game.tunables.assist_strength = 0.0;
    game
}

fn run(game: &mut Game, input: Input, secs: f32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..(secs / DT).round() as usize {
        game.step(&input, DT, &mut events);
    }
    events
}

fn press(game: &mut Game, input: Input) -> Vec<Event> {
    let mut events = Vec::new();
    game.step(&input, DT, &mut events);
    events
}

fn fire(dir: Vec2) -> Input {
    Input {
        aim: Some(dir),
        fire: true,
        ..Input::default()
    }
}

const RECALL: Input = Input {
    move_dir: Vec2::ZERO,
    aim: None,
    fire: false,
    recall_held: false,
    recall_released: true,
    dash: false,
    cycle: 0,
};

const DASH_TAP: Input = Input {
    move_dir: Vec2::ZERO,
    aim: None,
    fire: false,
    recall_held: false,
    recall_released: false,
    dash: true,
    cycle: 0,
};

#[test]
fn shells_fire_in_slot_order_and_run_out() {
    let mut game = game();
    for expected in [0, 1, 2] {
        assert_eq!(game.next_shell(), Some(expected));
        press(&mut game, fire(Vec2::X));
    }
    assert_eq!(game.next_shell(), None);
    assert!(
        press(&mut game, fire(Vec2::X))
            .iter()
            .all(|e| !matches!(e, Event::Fired { .. }))
    );
}

#[test]
fn a_recall_starts_the_clip_over_from_the_left() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 1.0);
    assert_eq!(game.next_shell(), Some(2));
    press(&mut game, RECALL);
    run(&mut game, Input::default(), 1.0);
    assert_eq!(game.next_shell(), Some(0));
}

#[test]
fn the_mark_is_always_on_the_shell_a_shot_would_fire() {
    let mut game = game();
    for _ in 0..3 {
        press(&mut game, fire(Vec2::X));
    }
    run(&mut game, Input::default(), 1.0);
    assert_eq!(game.up_next(), None);
    // The leftmost rests farthest off, so it lands last.
    for (shell, x) in game.shells.iter_mut().zip([14.0, 9.0, 3.0]) {
        shell.pos = Vec2::new(x, 0.0);
    }
    press(&mut game, RECALL);
    while game.shells[2].state != ShellState::Idle {
        // Nothing in hand yet: the mark waits on the leftmost.
        assert_eq!(game.next_shell(), None);
        assert_eq!(game.up_next(), Some(0));
        game.step(&Input::default(), DT, &mut Vec::new());
    }
    assert_eq!(game.shells[0].state, ShellState::Recalling);
    // The one that landed first is in hand, so it is marked and it is what goes out.
    assert_eq!(game.up_next(), Some(2));
    let events = press(&mut game, fire(Vec2::X));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Fired { shell: 2, .. }))
    );
    assert_eq!(game.shells[0].state, ShellState::Recalling);
}

#[test]
fn a_shot_buffered_just_before_a_catch_still_fires() {
    let mut game = game();
    for _ in 0..3 {
        press(&mut game, fire(Vec2::X));
    }
    run(&mut game, Input::default(), 0.5);
    press(&mut game, RECALL);
    let mut events = Vec::new();
    while !game.shells.iter().any(|s| s.state == ShellState::Caught) {
        game.step(&Input::default(), DT, &mut events);
    }
    events.clear();
    events.extend(press(&mut game, fire(Vec2::X)));
    events.extend(run(&mut game, Input::default(), 0.11));
    assert!(events.iter().any(|e| matches!(e, Event::Fired { .. })));
}

#[test]
fn recall_ignores_a_shell_fired_moments_ago() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 0.1);
    press(&mut game, RECALL);
    run(&mut game, Input::default(), 0.2);
    assert_ne!(game.shells[0].state, ShellState::Recalling);
    press(&mut game, RECALL);
    assert_eq!(game.shells[0].state, ShellState::Recalling);
}

#[test]
fn cycle_shell_moves_primed_cursor_and_remembers_recall_opener() {
    let mut game = game();
    game.set_clip_size(3);
    assert_eq!(game.next_shell(), Some(0));

    let events = press(
        &mut game,
        Input {
            cycle: 1,
            ..Input::default()
        },
    );
    assert_eq!(game.next_shell(), Some(1));
    assert_eq!(game.opener, 1);
    assert!(events.contains(&Event::ShellSelected { slot: 1 }));

    // Wrap left across idle shells: 1 -> 0 -> 2.
    press(
        &mut game,
        Input {
            cycle: -1,
            ..Input::default()
        },
    );
    press(
        &mut game,
        Input {
            cycle: -1,
            ..Input::default()
        },
    );
    assert_eq!(game.next_shell(), Some(2));
    assert_eq!(game.opener, 2);

    // Firing advances circularly (2 -> 0 -> 1); recall resets cursor back to opener (2).
    let fired = press(&mut game, fire(Vec2::X));
    assert!(
        fired
            .iter()
            .any(|e| matches!(e, Event::Fired { shell: 2, .. }))
    );
    assert_eq!(game.next_shell(), Some(0));
    run(&mut game, Input::default(), 0.4);
    press(&mut game, RECALL);
    run(&mut game, Input::default(), 1.0);
    assert_eq!(game.next_shell(), Some(2));
}

#[test]
fn swap_shells_reorders_slots_and_tracks_cursor() {
    let mut game = game();
    game.set_clip_size(3);
    game.kits[0].id = "a".into();
    game.kits[1].id = "b".into();
    game.kits[2].id = "c".into();
    game.primed = 0;
    game.opener = 0;

    assert!(game.swap_shells(0, 2));
    assert_eq!(&*game.kits[0].id, "c");
    assert_eq!(&*game.kits[2].id, "a");
    assert_eq!(game.primed, 2);
    assert_eq!(game.opener, 2);
    assert!(!game.swap_shells(0, 99));
}

#[test]
fn dashing_past_an_enemy_shot_emits_one_near_miss_and_bumps_combo() {
    let mut game = game();
    let start = game.player.pos;
    // Shot flies close by perpendicular to our dash without colliding.
    game.world.shots.push(sim::world::Shot::new(
        start + Vec2::new(-0.2, 1.3),
        Vec2::new(6.0, 0.0),
    ));
    let mut events = press(
        &mut game,
        Input {
            move_dir: Vec2::X,
            dash: true,
            ..Input::default()
        },
    );
    events.extend(run(&mut game, Input::default(), 0.25));
    let count = events
        .iter()
        .filter(|e| matches!(e, Event::NearMiss { .. }))
        .count();
    assert_eq!(count, 1);
    assert_eq!(game.combo, 1);
    assert!(game.score >= 40);
    assert!(
        game.player.grace > 0.0,
        "a close call should grant brief post-dodge protection"
    );
}

#[test]
fn close_call_blocks_an_immediate_follow_up_hit_until_grace_expires() {
    let mut game = game();
    let start = game.player.pos;
    game.world.shots.push(sim::world::Shot::new(
        start + Vec2::new(-0.2, 1.3),
        Vec2::new(6.0, 0.0),
    ));
    let events = press(
        &mut game,
        Input {
            move_dir: Vec2::X,
            dash: true,
            ..Input::default()
        },
    );
    let mut all = events;
    all.extend(run(&mut game, Input::default(), 0.22));
    assert!(all.iter().any(|e| matches!(e, Event::NearMiss { .. })));
    assert_eq!(game.player.dash_left.max(0.0), 0.0);
    assert!(game.player.grace > 0.0);

    let petals_before = game.player.petals;
    let follow_up = game.player.pos;
    game.world
        .shots
        .push(sim::world::Shot::new(follow_up, Vec2::ZERO));
    let hit_events = run(&mut game, Input::default(), 0.05);
    assert!(
        !hit_events
            .iter()
            .any(|e| matches!(e, Event::PlayerHit { .. })),
        "follow-up shot during close-call grace should not hurt"
    );
    assert_eq!(game.player.petals, petals_before);

    // After grace runs out, a shot hurts again.
    run(&mut game, Input::default(), 0.6);
    assert_eq!(game.player.grace, 0.0);
    let later = game.player.pos;
    game.world
        .shots
        .push(sim::world::Shot::new(later, Vec2::ZERO));
    let hurt_events = run(&mut game, Input::default(), 0.05);
    assert!(
        hurt_events
            .iter()
            .any(|e| matches!(e, Event::PlayerHit { .. }))
    );
    assert_eq!(game.player.petals, petals_before - 1);
}

#[test]
fn shell_settles_after_its_last_bounce_and_stays_inside() {
    let mut game = Game::new(room(Vec2::splat(3.0)), Vec2::ZERO);
    game.tunables.assist_strength = 0.0;
    let mut events = press(&mut game, fire(Vec2::new(1.0, 0.6)));
    events.extend(run(&mut game, Input::default(), 3.0));
    let bounces = events
        .iter()
        .filter(|e| matches!(e, Event::Bounced { .. }))
        .count();
    // It may still touch a wall while braking after the last counted bounce.
    assert!(bounces as u32 >= shell::MAX_BOUNCES, "{bounces}");
    let resting = &game.shells[0];
    assert_eq!(resting.state, ShellState::Sitting);
    assert_eq!(resting.vel, Vec2::ZERO);
    assert!(game.arena.is_free(resting.pos, shell::RADIUS));
}

#[test]
fn slow_shell_settles_without_bouncing() {
    let mut game = Game::new(room(Vec2::splat(200.0)), Vec2::ZERO);
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 4.0);
    assert_eq!(game.shells[0].state, ShellState::Sitting);
    assert_eq!(game.shells[0].bounces, 0);
}

#[test]
fn recall_sweep_hits_a_target_it_would_otherwise_jump_over() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 0.4);
    let landing = game.shells[0].pos;
    assert!(landing.x > 6.0);
    // Placed only now, between the shell and the player.
    game.add_target(Vec2::new(landing.x / 2.0, landing.y), Vec2::ZERO);
    press(&mut game, RECALL);
    // One enormous step moves the shell clean past the target.
    let mut events = Vec::new();
    game.step(&Input::default(), 0.5, &mut events);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Struck { .. } | Event::Destroyed { .. })),
        "{events:?}"
    );
}

#[test]
fn fast_flight_hits_a_target_it_would_otherwise_tunnel_through() {
    let mut game = game();
    game.add_target(Vec2::new(8.0, 0.0), Vec2::ZERO);
    press(&mut game, fire(Vec2::X));
    let mut events = Vec::new();
    game.step(&Input::default(), 0.5, &mut events);
    assert!(events.iter().any(|e| matches!(e, Event::Struck { .. })));
    assert!(game.shells[0].pos.x < 8.0, "a surviving target deflects");
}

#[test]
fn preview_lights_up_only_when_the_path_crosses_a_target() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 0.4);
    assert!(!game.recall_preview().next().unwrap().hot);
    let half_way = game.shells[0].pos / 2.0;
    game.add_target(half_way, Vec2::ZERO);
    assert!(game.recall_preview().next().unwrap().hot);
}

/// Recalls a resting shell and steps until it is about `lead` seconds from arriving.
fn recall_until_close(game: &mut Game, lead: f32) -> Vec<Event> {
    press(game, fire(Vec2::X));
    run(game, Input::default(), 1.0);
    let mut events = press(game, RECALL);
    let close = player::RADIUS + shell::RADIUS + shell::RECALL_END_SPEED * lead;
    while game.shells[0].pos.distance(game.player.pos) > close {
        game.step(&Input::default(), DT, &mut events);
    }
    events
}

fn perfect(events: &[Event]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::PerfectCatch { .. }))
}

#[test]
fn tap_as_the_shell_arrives_is_a_perfect_catch_and_supercharges() {
    let mut game = game();
    recall_until_close(&mut game, 0.08);
    let mut events = press(&mut game, DASH_TAP);
    events.extend(run(&mut game, Input::default(), 0.3));
    assert!(perfect(&events), "{events:?}");
    assert!(game.shells[0].supercharged);
    // It is back in the leftmost slot, so it fires next.
    let events = press(&mut game, fire(Vec2::X));
    assert!(events.contains(&Event::Fired {
        shell: 0,
        supercharged: true
    }));
    assert!(game.shells[0].vel.length() > shell::LAUNCH_SPEED * 1.2);
}

#[test]
fn catch_without_a_tap_is_ordinary() {
    let mut game = game();
    let mut events = recall_until_close(&mut game, 0.08);
    events.extend(run(&mut game, Input::default(), 0.3));
    assert!(events.iter().any(|e| matches!(e, Event::Caught { .. })));
    assert!(!perfect(&events));
}

#[test]
fn tap_just_after_arrival_still_counts() {
    let mut game = game();
    let mut events = recall_until_close(&mut game, 0.02);
    while game.shells[0].state != ShellState::Caught {
        game.step(&Input::default(), DT, &mut events);
    }
    assert!(!perfect(&events));
    assert!(perfect(&press(&mut game, DASH_TAP)));
}

#[test]
fn skating_squarely_into_a_returning_shell_is_perfect() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 1.2);
    let skate = Input {
        move_dir: Vec2::X,
        ..Input::default()
    };
    let mut events = run(&mut game, skate, 0.35);
    events.extend(press(
        &mut game,
        Input {
            recall_released: true,
            ..skate
        },
    ));
    events.extend(run(&mut game, skate, 0.6));
    assert!(perfect(&events), "{events:?}");
}

/// Deterministic pseudo-random numbers in `0..1`.
fn random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

#[test]
fn no_shell_ever_escapes_a_concave_room() {
    let arena = Arena {
        boundary: [
            (-9.0, -7.0),
            (9.0, -7.0),
            (9.0, 7.0),
            (2.0, 7.0),
            (0.0, 0.0),
            (-2.0, 7.0),
            (-9.0, 7.0),
        ]
        .map(Vec2::from)
        .to_vec(),
        pillars: vec![(Vec2::new(-4.0, -2.0), 1.2)],
        walls: vec![sim::arena::WallSeg::new(
            Vec2::new(3.0, -3.0),
            Vec2::new(6.0, 0.0),
            sim::content::WallKind::Stone,
        )],
        ..Arena::default()
    };
    let mut seed = 7;
    let mut game = Game::new(arena, Vec2::new(0.0, -4.0));
    game.set_clip_size(4);
    let mut events = Vec::new();
    for step in 0..30_000 {
        let input = Input {
            move_dir: Vec2::from_angle(step as f32 * 0.011),
            aim: Some(Vec2::from_angle(random(&mut seed) * std::f32::consts::TAU)),
            fire: random(&mut seed) < 0.05,
            recall_released: random(&mut seed) < 0.01,
            dash: random(&mut seed) < 0.01,
            ..Input::default()
        };
        // Include long frames, the worst case for tunnelling.
        let dt = if step % 97 == 0 { 0.1 } else { DT };
        game.step(&input, dt, &mut events);
        assert!(
            !events.iter().any(|e| matches!(e, Event::Recovered { .. })),
            "step {step}: collision let a shell out"
        );
        events.clear();
        for s in &game.shells {
            assert!(
                s.state == ShellState::Recalling
                    || matches!(s.state, ShellState::Idle | ShellState::Caught)
                    || point_in_polygon(s.pos, &game.arena.boundary),
                "step {step}: {s:?}"
            );
        }
    }
}

#[test]
fn a_shell_forced_out_of_bounds_is_recovered_not_lost() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    game.shells[0].pos = Vec2::new(40.0, f32::NAN);
    let events = press(&mut game, Input::default());
    assert!(events.contains(&Event::Recovered { shell: 0 }));
    assert_eq!(game.shells[0].state, ShellState::Sitting);
    assert!(game.arena.is_free(game.shells[0].pos, shell::RADIUS));
    assert_eq!(game.shells.len(), 3);
}

#[test]
fn skater_reaches_top_speed_then_glides_to_a_stop_in_a_quarter_second() {
    let mut game = Game::new(room(Vec2::splat(100.0)), Vec2::ZERO);
    let skate = Input {
        move_dir: Vec2::X,
        ..Input::default()
    };
    run(&mut game, skate, 0.5);
    assert!((game.player.vel.length() - player::MAX_SPEED).abs() < 1e-3);
    run(&mut game, Input::default(), 0.2);
    assert!(game.player.vel.length() > 0.0);
    run(&mut game, Input::default(), 0.1);
    assert_eq!(game.player.vel, Vec2::ZERO);
}

#[test]
fn circling_the_stick_never_beats_top_speed() {
    let mut game = Game::new(room(Vec2::splat(100.0)), Vec2::ZERO);
    for rate in [1.0, 2.5, 3.0, 6.0] {
        for step in 0..600 {
            let skate = Input {
                move_dir: Vec2::from_angle(step as f32 * DT * rate),
                ..Input::default()
            };
            press(&mut game, skate);
            let speed = game.player.vel.length();
            assert!(speed <= player::MAX_SPEED + 1e-3, "{rate} rad/s: {speed}");
        }
    }
}

#[test]
fn dash_length_is_not_stretched_by_leftover_speed() {
    let mut game = Game::new(room(Vec2::splat(100.0)), Vec2::ZERO);
    let skate = Input {
        move_dir: Vec2::X,
        ..Input::default()
    };
    press(
        &mut game,
        Input {
            dash: true,
            ..skate
        },
    );
    run(&mut game, Input::default(), 0.6);
    // 3.4 m of dash plus a normal quarter-second glide.
    assert!(game.player.pos.x < 5.2, "{}", game.player.pos.x);
}

#[test]
fn a_tap_from_standstill_catches_without_dashing() {
    let mut game = game();
    let events = press(&mut game, DASH_TAP);
    run(&mut game, Input::default(), 0.3);
    assert!(!events.contains(&Event::Dashed));
    assert_eq!(game.player.pos, Vec2::ZERO);
}

#[test]
fn mashing_through_a_long_recall_is_not_rewarded() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 1.5);
    let mut events = press(&mut game, RECALL);
    for step in 0..90 {
        let tap = step % 12 == 0;
        events.extend(press(
            &mut game,
            Input {
                dash: tap,
                ..Input::default()
            },
        ));
    }
    assert!(events.iter().any(|e| matches!(e, Event::Caught { .. })));
    assert!(!perfect(&events), "{events:?}");
}

#[test]
fn a_press_shortly_before_a_shell_lands_still_fires_it() {
    let mut game = game();
    for _ in 0..3 {
        press(&mut game, fire(Vec2::X));
    }
    run(&mut game, Input::default(), 1.0);
    press(&mut game, RECALL);
    let close = player::RADIUS + shell::RADIUS + shell::RECALL_END_SPEED * 0.1;
    while game
        .shells
        .iter()
        .all(|s| s.pos.distance(game.player.pos) > close)
    {
        press(&mut game, Input::default());
    }
    let mut events = press(&mut game, fire(Vec2::X));
    events.extend(run(&mut game, Input::default(), 0.3));
    assert!(events.iter().any(|e| matches!(e, Event::Fired { .. })));
}

#[test]
fn a_braking_shell_still_strikes_what_it_reaches() {
    let mut game = game();
    press(&mut game, fire(Vec2::X));
    game.shells[0].bounces = shell::MAX_BOUNCES;
    let ahead = game.shells[0].pos + Vec2::new(2.0, 0.0);
    game.add_target(ahead, Vec2::ZERO);
    let events = run(&mut game, Input::default(), 0.5);
    assert!(events.iter().any(|e| matches!(e, Event::Struck { .. })));
}

#[test]
fn one_recall_through_three_foes_counts_as_a_skewer_and_regrows_a_petal() {
    let catalog = sim::registry::Catalog::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/content"
    )))
    .expect("shipped content loads");
    let mut game = Game::new(room(Vec2::new(20.0, 12.0)), Vec2::new(-15.0, 0.0));
    game.set_clip_size(1);
    game.tunables.assist_strength = 0.0;
    game.player.petals = 1;
    press(&mut game, fire(Vec2::X));
    run(&mut game, Input::default(), 5.0);
    let far = game.shells[0].pos;
    for k in 1..=3 {
        let at = game.player.pos.lerp(far, k as f32 * 0.25);
        let uid = game
            .spawn_entity(&catalog, "pebble_bot", at, Vec2::X)
            .expect("spawns");
        let foe = game.world.entities.iter_mut().find(|e| e.body.uid == uid);
        foe.expect("is there").body.health = 0.1;
    }

    let mut events = press(&mut game, RECALL);
    let mut most = 0;
    for _ in 0..300 {
        events.extend(press(&mut game, Input::default()));
        most = most.max(game.recall_kills());
    }
    assert_eq!(most, 3);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::PetalRegrown { .. })),
        "{events:?}"
    );
}
