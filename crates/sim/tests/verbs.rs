//! Tags and verbs, hazards, enemies, shells, mods and their pedestals, on shipped content.

use std::path::{Path, PathBuf};

use glam::Vec2;
use sim::arena::Arena;
use sim::content::Tag;
use sim::entity::{Body, Cause, Damage, Ink, Mark, Outcome, Tags};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::pedestal::Pedestal;
use sim::registry::Catalog;
use sim::shell::ShellState;
use sim::tuning::{combat, player, shell, world as rules};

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
        let telegraph = game.marks().iter().any(|m| {
            matches!(
                m,
                Mark::Line {
                    ink: Ink::Telegraph,
                    ..
                }
            )
        });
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
        for mark in game.marks() {
            if let Mark::Line {
                b,
                ink: Ink::Telegraph,
                ..
            } = mark
            {
                line_end = Some(b.y);
            }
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
