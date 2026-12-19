//! Attempts to break the sim: corners, junctions, point-blank shots, odd frame times, clip
//! changes mid-flight, late taps and the shipped shapes.

use std::path::Path;

use glam::Vec2;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::catch::LATE_SECS;
use sim::collision::{closest_on_segment, point_in_polygon};
use sim::content::{Content, Obstacle, ShapeDefinition};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::shell::ShellState;
use sim::tuning::{arena as rules, player, shell};

const DT: f32 = 1.0 / STEP_HZ as f32;

/// Deterministic pseudo-random numbers in `0..1`.
fn random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

fn random_dir(state: &mut u64) -> Vec2 {
    Vec2::from_angle(random(state) * std::f32::consts::TAU)
}

fn points(list: &[(f32, f32)]) -> Vec<Vec2> {
    list.iter().copied().map(Vec2::from).collect()
}

fn rectangle(half: Vec2) -> Vec<Vec2> {
    points(&[
        (-half.x, -half.y),
        (half.x, -half.y),
        (half.x, half.y),
        (-half.x, half.y),
    ])
}

fn shapes() -> Vec<ShapeDefinition> {
    Content::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content"))
        .unwrap_or_else(|e| panic!("{e}"))
        .shapes
}

/// How far a circle reaches into the nearest solid thing.
fn depth_ex(arena: &Arena, pos: Vec2, radius: f32, include_grates: bool) -> f32 {
    let mut worst = 0.0f32;
    for [a, b] in arena.edges() {
        worst = worst.max(radius - closest_on_segment(pos, a, b).distance(pos));
    }
    for w in &arena.walls {
        if !w.alive || (!include_grates && w.kind == sim::content::WallKind::Grate) {
            continue;
        }
        let [a, b] = w.seg;
        let reach = radius + WALL_HALF_THICKNESS;
        worst = worst.max(reach - closest_on_segment(pos, a, b).distance(pos));
    }
    for &(c, r) in &arena.pillars {
        worst = worst.max(radius + r - c.distance(pos));
    }
    worst
}

fn depth(arena: &Arena, pos: Vec2, radius: f32) -> f32 {
    depth_ex(arena, pos, radius, true)
}

fn crosses(p: Vec2, q: Vec2, a: Vec2, b: Vec2) -> bool {
    let (d, e) = (q - p, b - a);
    let den = d.perp_dot(e);
    if den.abs() < 1e-9 {
        return false;
    }
    let t = (a - p).perp_dot(e) / den;
    let u = (a - p).perp_dot(d) / den;
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
}

/// The shipped shapes plus two nastier ones with acute corners and touching wall ends.
fn arenas() -> Vec<(String, Arena, Vec2)> {
    let mut list: Vec<_> = shapes()
        .iter()
        .map(|s| {
            let game = Game::from_shape(s);
            (s.id.clone(), game.arena.clone(), game.spawn())
        })
        .collect();
    list.push((
        "acute_wedge".into(),
        Arena {
            boundary: points(&[(0.0, 0.0), (24.0, -4.0), (24.0, 4.0)]),
            ..Arena::default()
        },
        Vec2::new(18.0, 0.0),
    ));
    list.push((
        "acute_walls".into(),
        Arena {
            boundary: rectangle(Vec2::new(12.0, 10.0)),
            walls: vec![
                sim::arena::WallSeg::new(
                    Vec2::new(-6.0, 0.0),
                    Vec2::new(4.0, -1.5),
                    sim::content::WallKind::Stone,
                ),
                sim::arena::WallSeg::new(
                    Vec2::new(-6.0, 0.0),
                    Vec2::new(4.0, 1.5),
                    sim::content::WallKind::Stone,
                ),
                sim::arena::WallSeg::new(
                    Vec2::new(4.0, 4.0),
                    Vec2::new(8.0, 4.0),
                    sim::content::WallKind::Stone,
                ),
                sim::arena::WallSeg::new(
                    Vec2::new(8.0, 4.0),
                    Vec2::new(4.0, 6.0),
                    sim::content::WallKind::Stone,
                ),
            ],
            pillars: vec![(Vec2::new(-4.0, -6.0), 1.0)],
            ..Arena::default()
        },
        Vec2::new(8.0, 0.0),
    ));
    list
}

/// Random play with wall hugging, dashes, long and uneven frames, zero drag, supercharges and
/// clip changes mid-flight. Nothing may end up inside geometry or on the far side of a wall.
#[test]
fn nothing_enters_or_crosses_geometry_under_random_play() {
    for (name, arena, spawn) in arenas() {
        for run in 0..24u64 {
            let mut seed = run * 977 + 5;
            let mut game = Game::new(arena.clone(), spawn);
            if run % 3 == 0 {
                game.tunables.flight_drag = 0.0;
            }
            game.spawn_dummies();
            for _ in 0..6 {
                let at = Vec2::new(
                    random(&mut seed) * 40.0 - 20.0,
                    random(&mut seed) * 24.0 - 12.0,
                );
                game.add_target(at, Vec2::ZERO);
            }
            let mut events = Vec::new();
            let mut heading = Vec2::X;
            for step in 0..3000 {
                if step % 150 == 0 {
                    heading = random_dir(&mut seed);
                }
                if random(&mut seed) < 0.005 {
                    // Anywhere from a fresh run's clip to a full one.
                    game.set_clip_size((random(&mut seed) * shell::MAX_CLIP as f32) as usize + 1);
                }
                let aim = if random(&mut seed) < 0.5 {
                    heading
                } else {
                    random_dir(&mut seed)
                };
                let dt = match run % 4 {
                    0 | 1 => DT,
                    2 => random(&mut seed) * 0.05 + 0.0005,
                    _ if step % 31 == 0 => 0.4,
                    _ => DT,
                };
                let input = Input {
                    move_dir: heading,
                    aim: Some(aim),
                    fire: random(&mut seed) < 0.1,
                    recall_released: random(&mut seed) < 0.01,
                    dash: random(&mut seed) < 0.03,
                    ..Input::default()
                };
                let before: Vec<_> = game.shells.iter().map(|s| (s.state, s.pos)).collect();
                let player_before = game.player.pos;
                events.clear();
                game.step(&input, dt, &mut events);
                let at = format!("{name} run {run} step {step}");

                assert!(
                    !events.iter().any(|e| matches!(e, Event::Recovered { .. })),
                    "{at}: a shell left the floor"
                );
                assert!(
                    point_in_polygon(game.player.pos, &game.arena.boundary)
                        && depth(&game.arena, game.player.pos, player::RADIUS) < 0.005,
                    "{at}: player at {}",
                    game.player.pos
                );
                let barriers: Vec<_> = game
                    .arena
                    .edges()
                    .chain(game.arena.walls.iter().filter(|w| w.alive).map(|w| w.seg))
                    .collect();
                let solid_barriers: Vec<_> = game
                    .arena
                    .edges()
                    .chain(
                        game.arena
                            .walls
                            .iter()
                            .filter(|w| w.alive && w.kind != sim::content::WallKind::Grate)
                            .map(|w| w.seg),
                    )
                    .collect();
                for &[a, b] in &barriers {
                    assert!(
                        !crosses(player_before, game.player.pos, a, b),
                        "{at}: player crossed {a}..{b}"
                    );
                }
                for (i, s) in game.shells.iter().enumerate() {
                    if !matches!(
                        s.state,
                        ShellState::Launched | ShellState::Flying | ShellState::Sitting
                    ) {
                        continue;
                    }
                    assert!(
                        depth_ex(&game.arena, s.pos, shell::RADIUS, false) < 0.005,
                        "{at}: shell inside geometry: {s:?}"
                    );
                    if before[i].0 == s.state && dt <= DT {
                        for &[a, b] in &solid_barriers {
                            assert!(
                                !crosses(before[i].1, s.pos, a, b),
                                "{at}: shell crossed {a}..{b}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Fires, lets the shell rest, recalls it, then taps `steps` fixed steps after the catch.
fn perfect_after_late_tap(steps: u32) -> bool {
    let arena = Arena {
        boundary: rectangle(Vec2::new(16.0, 12.0)),
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::ZERO);
    game.tunables.assist_strength = 0.0;
    let mut events = Vec::new();
    let fire = Input {
        aim: Some(Vec2::X),
        fire: true,
        ..Input::default()
    };
    game.step(&fire, DT, &mut events);
    for _ in 0..120 {
        game.step(&Input::default(), DT, &mut events);
    }
    let recall = Input {
        recall_released: true,
        ..Input::default()
    };
    game.step(&recall, DT, &mut events);
    while game.shells[0].state != ShellState::Caught {
        game.step(&Input::default(), DT, &mut events);
    }
    for _ in 1..steps {
        game.step(&Input::default(), DT, &mut events);
    }
    events.clear();
    let tap = Input {
        dash: true,
        ..Input::default()
    };
    game.step(&tap, DT, &mut events);
    events
        .iter()
        .any(|e| matches!(e, Event::PerfectCatch { .. }))
}

#[test]
fn a_tap_more_than_50ms_after_arrival_is_not_a_perfect_catch() {
    assert!(perfect_after_late_tap(5), "41.7 ms is inside the window");
    let steps = 7;
    assert!(steps as f32 * DT > LATE_SECS);
    assert!(
        !perfect_after_late_tap(steps),
        "58.3 ms after arrival is past the {LATE_SECS} s late window"
    );
}

#[test]
fn recovery_from_very_far_away_still_lands_in_open_floor() {
    let arena = Arena {
        boundary: rectangle(Vec2::new(16.0, 12.0)),
        pillars: vec![(Vec2::ZERO, 2.0)],
        ..Arena::default()
    };
    let spot = arena.recover(Vec2::new(500.0, 0.0), shell::RADIUS);
    assert!(
        arena.is_free(spot, shell::RADIUS),
        "recovered into geometry at {spot}"
    );
}

fn segment_gap(a: [Vec2; 2], b: [Vec2; 2]) -> f32 {
    if crosses(a[0], a[1], b[0], b[1]) {
        return 0.0;
    }
    [(a[0], b), (a[1], b), (b[0], a), (b[1], a)]
        .into_iter()
        .map(|(p, [from, to])| closest_on_segment(p, from, to).distance(p))
        .fold(f32::MAX, f32::min)
}

/// An obstacle as thickened segments; a pillar is a segment of zero length.
fn solid(obstacle: &Obstacle) -> (Vec<[Vec2; 2]>, f32) {
    match obstacle {
        Obstacle::Pillar { center, radius, .. } => {
            (vec![[Vec2::from(*center), Vec2::from(*center)]], *radius)
        }
        Obstacle::Wall { points, .. } => (
            points
                .windows(2)
                .map(|p| [Vec2::from(p[0]), Vec2::from(p[1])])
                .collect(),
            WALL_HALF_THICKNESS,
        ),
    }
}

fn closest_gap(a: &[[Vec2; 2]], b: &[[Vec2; 2]]) -> f32 {
    a.iter()
        .flat_map(|&x| b.iter().map(move |&y| segment_gap(x, y)))
        .fold(f32::MAX, f32::min)
}

#[test]
fn shipped_shapes_keep_obstacle_gaps_and_doorways() {
    for shape in shapes() {
        let arena = Arena::from_shape(&shape);
        let edges: Vec<_> = arena.edges().collect();
        let solids: Vec<_> = shape.obstacles.iter().map(solid).collect();
        for (i, (segments, half)) in solids.iter().enumerate() {
            let to_edge = closest_gap(segments, &edges) - half;
            assert!(
                to_edge >= rules::MIN_OBSTACLE_GAP,
                "{}: obstacle {i} is {to_edge} m from the outline",
                shape.id
            );
            for (j, (other, other_half)) in solids.iter().enumerate().skip(i + 1) {
                let gap = closest_gap(segments, other) - half - other_half;
                assert!(
                    gap >= rules::MIN_OBSTACLE_GAP,
                    "{}: obstacles {i} and {j} are {gap} m apart",
                    shape.id
                );
            }
        }

        let half_door = rules::MIN_DOORWAY / 2.0;
        for &door in std::iter::once(&shape.entrance).chain(&shape.exits) {
            let door = Vec2::from(door);
            let fits = edges.iter().any(|&[a, b]| {
                closest_on_segment(door, a, b).distance(door) < 1e-3
                    && door.distance(a) >= half_door
                    && door.distance(b) >= half_door
            });
            assert!(fits, "{}: no room for a doorway at {door}", shape.id);
            for (segments, half) in &solids {
                let gap = closest_gap(segments, &[[door, door]]) - half;
                assert!(gap >= half_door, "{}: doorway {door} is blocked", shape.id);
            }
        }
    }
}

#[test]
fn practice_dummies_sway_clear_of_geometry_and_the_entrance() {
    let practice = |s: &ShapeDefinition| s.purpose == sim::content::Purpose::Practice;
    for shape in shapes().into_iter().filter(practice) {
        let mut game = Game::from_shape(&shape);
        game.spawn_dummies();
        let entrance = Vec2::from(shape.entrance);
        let mut events = Vec::new();
        // Longer than one full sway cycle.
        for _ in 0..(8.0 / DT) as usize {
            game.step(&Input::default(), DT, &mut events);
            for target in game.world.bodies() {
                assert!(
                    depth(&game.arena, target.pos, target.radius) == 0.0,
                    "{}: dummy inside geometry at {}",
                    shape.id,
                    target.pos
                );
                assert!(
                    target.pos.distance(entrance) >= rules::ENEMY_SPAWN_CLEARANCE,
                    "{}: dummy crowds the entrance at {}",
                    shape.id,
                    target.pos
                );
            }
        }
    }
}
