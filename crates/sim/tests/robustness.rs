//! Random play, every combination, and regressions for faults found by trying to break the
//! game.
//!
//! `FUZZ_RUNS=600 cargo test --test robustness` fuzzes ten times as long as usual.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use glam::Vec2;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::collision::{closest_on_segment, point_in_polygon};
use sim::content::{Content, Tag};
use sim::entity::{Body, Cause, Damage, Tags};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::player::Player;
use sim::registry::Catalog;
use sim::shell::ShellState;
use sim::tuning::{player, shell};

const DT: f32 = 1.0 / STEP_HZ as f32;

fn content_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/content")
}

fn catalog() -> Catalog {
    Catalog::load(&content_root()).unwrap_or_else(|e| panic!("{e:#?}"))
}

fn random(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

fn pick<'a, T>(state: &mut u64, list: &'a [T]) -> &'a T {
    &list[(random(state) * list.len() as f32) as usize % list.len()]
}

fn points(list: &[(f32, f32)]) -> Vec<Vec2> {
    list.iter().copied().map(Vec2::from).collect()
}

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

fn arenas(c: &Catalog) -> Vec<(String, Arena, Vec2)> {
    let mut list: Vec<_> = c
        .content
        .shapes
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
        "concave_u".into(),
        Arena {
            boundary: points(&[
                (-12.0, -10.0),
                (12.0, -10.0),
                (12.0, 10.0),
                (4.0, 10.0),
                (4.0, -2.0),
                (-4.0, -2.0),
                (-4.0, 10.0),
                (-12.0, 10.0),
            ]),
            walls: vec![sim::arena::WallSeg::new(
                Vec2::new(-8.0, 0.0),
                Vec2::new(-8.0, 4.0),
                sim::content::WallKind::Stone,
            )],
            pillars: vec![(Vec2::new(8.0, -5.0), 1.0)],
            ..Arena::default()
        },
        Vec2::new(-8.0, -5.0),
    ));
    list
}

fn fuzz_runs() -> u64 {
    std::env::var("FUZZ_RUNS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(60)
}

/// Random play with everything spawned, loaded and fitted at random. Collects the first
/// instance of each kind of broken invariant.
#[test]
fn fuzz_invariants() {
    let c = catalog();
    let ids: Vec<String> = c
        .content
        .hazards
        .iter()
        .chain(&c.content.enemies)
        .chain(&c.content.wardens)
        .map(|d| d.id.clone())
        .collect();
    let shells: Vec<String> = c.content.shells.iter().map(|d| d.id.clone()).collect();
    let mods: Vec<String> = c.content.mods.iter().map(|d| d.id.clone()).collect();
    let mut found: BTreeMap<String, String> = BTreeMap::new();

    for (name, arena, spawn) in arenas(&c) {
        for run in 0..fuzz_runs() {
            let mut seed = run * 7919 + 11;
            let mut game = Game::new(arena.clone(), spawn);
            let mut events = Vec::new();
            let mut heading = Vec2::X;
            let mut recalled_at = [None::<u32>; shell::MAX_CLIP];
            // Set while there are foes whose defeat has not been announced.
            let mut owed = false;
            for step in 0..3600u32 {
                if step % 120 == 0 {
                    heading = Vec2::from_angle(random(&mut seed) * 6.3);
                }
                if random(&mut seed) < 0.012 && game.world.entities.len() < 24 {
                    let at = match (random(&mut seed) * 4.0) as u32 {
                        0 => game.player.pos,
                        1 => game.shells[0].pos,
                        _ => Vec2::new(
                            random(&mut seed) * 36.0 - 14.0,
                            random(&mut seed) * 24.0 - 12.0,
                        ),
                    };
                    let id = pick(&mut seed, &ids).clone();
                    let facing = Vec2::from_angle(random(&mut seed) * 6.3);
                    game.spawn_entity(&c, &id, at, facing);
                    owed |= c.entity_def(&id).is_some_and(|(_, foe)| foe);
                }
                if random(&mut seed) < 0.008 {
                    let slot = (random(&mut seed) * game.shells.len() as f32) as usize;
                    let id = pick(&mut seed, &shells).clone();
                    game.load_shell(slot, &c, &id);
                }
                if random(&mut seed) < 0.006 {
                    let id = pick(&mut seed, &mods).clone();
                    if game.has_mod(&id) {
                        game.remove_mod(&id);
                    } else {
                        game.add_mod(&c, &id);
                    }
                }
                if random(&mut seed) < 0.002 {
                    // Anywhere from a fresh run's clip to a full one.
                    game.set_clip_size((random(&mut seed) * shell::MAX_CLIP as f32) as usize + 1);
                }
                if random(&mut seed) < 0.0007 {
                    game.world.clear();
                    owed = false;
                }
                let aim = if random(&mut seed) < 0.5 {
                    heading
                } else {
                    let targets: Vec<Vec2> = game.world.bodies().map(|b| b.pos).collect();
                    if targets.is_empty() {
                        Vec2::from_angle(random(&mut seed) * 6.3)
                    } else {
                        *pick(&mut seed, &targets) - game.player.pos
                    }
                };
                let input = Input {
                    move_dir: if random(&mut seed) < 0.8 {
                        heading
                    } else {
                        Vec2::ZERO
                    },
                    aim: Some(aim),
                    fire: random(&mut seed) < 0.06,
                    recall_released: random(&mut seed) < 0.012,
                    dash: random(&mut seed) < 0.02,
                    ..Input::default()
                };
                events.clear();
                game.step(&input, DT, &mut events);
                game.marks();

                let at = format!("{name} run {run} step {step}");
                let mut report = |key: &str, what: String| {
                    found.entry(key.into()).or_insert(format!("{at}: {what}"));
                };
                let inside = |p: Vec2| p.is_finite() && point_in_polygon(p, &game.arena.boundary);
                let p = &game.player;
                if !inside(p.pos) || !p.vel.is_finite() {
                    report("player off floor", format!("{} {}", p.pos, p.vel));
                }
                if depth(&game.arena, p.pos, player::RADIUS) > 0.01 {
                    report("player in geometry", format!("{}", p.pos));
                }
                if p.vel.length() > 60.0 {
                    report("player very fast", format!("{}", p.vel));
                }
                for (i, s) in game.shells.iter().enumerate() {
                    if !s.pos.is_finite() || !s.vel.is_finite() {
                        report("shell not finite", format!("{i} {s:?}"));
                    }
                    if matches!(
                        s.state,
                        ShellState::Launched | ShellState::Flying | ShellState::Sitting
                    ) {
                        if !inside(s.pos) {
                            report("shell off floor", format!("{i} {:?} {}", s.state, s.pos));
                        }
                        if depth_ex(&game.arena, s.pos, shell::RADIUS, false) > 0.01 {
                            report("shell in geometry", format!("{i} {:?} {}", s.state, s.pos));
                        }
                    }
                    if s.state == ShellState::Recalling {
                        let since = *recalled_at[i].get_or_insert(step);
                        if step - since > 700 {
                            report("recall stuck", format!("{i} {s:?}"));
                        }
                    } else {
                        recalled_at[i] = None;
                    }
                }
                for b in game.world.bodies() {
                    if !inside(b.pos) || !b.vel.is_finite() {
                        report("body off floor", format!("{} {} {}", b.kind, b.pos, b.vel));
                    }
                    if !b.floor && b.half_length == 0.0 && b.tags.has(sim::content::Tag::Movable) {
                        let d = depth(&game.arena, b.pos, b.radius);
                        if d > 0.01 {
                            report(
                                "loose body in geometry",
                                format!("{} {} {d}", b.kind, b.pos),
                            );
                        }
                    }
                }
                let cleared = events.iter().filter(|e| **e == Event::RoomCleared).count();
                if cleared > usize::from(owed) {
                    report("room cleared when nothing was owed", format!("{cleared}"));
                }
                owed &= cleared == 0;
                if owed && !game.world.entities.iter().any(|e| e.body.foe) {
                    report("room clear never announced", String::new());
                }
            }
            // Every shell must come home.
            game.world.clear();
            for _ in 0..90 {
                game.step(&Input::default(), DT, &mut events);
            }
            let home = Input {
                recall_released: true,
                ..Input::default()
            };
            game.step(&home, DT, &mut events);
            for _ in 0..600 {
                game.step(&Input::default(), DT, &mut events);
            }
            if game.shells.iter().any(|s| s.state != ShellState::Idle) {
                found
                    .entry("shell never came home".into())
                    .or_insert(format!("{name} run {run}: {:?}", game.shells));
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// The same seed gives the same game.
#[test]
fn determinism_with_everything_in_play() {
    let c = catalog();
    let play = || {
        let shape = c
            .content
            .shapes
            .iter()
            .find(|s| s.id == "wide_basin")
            .unwrap();
        let mut game = Game::from_shape(shape);
        game.set_clip_size(3);
        sim::practice::lay_out(&mut game, &c);
        for (slot, id) in ["tether_shell", "prism_shell", "arc_shell"]
            .iter()
            .enumerate()
        {
            game.load_shell(slot, &c, id);
        }
        for def in &c.content.mods {
            game.add_mod(&c, &def.id);
        }
        let mut events = Vec::new();
        let mut log = String::new();
        for step in 0..6000u64 {
            let input = sim::script::input(&game, step);
            game.step(&input, DT, &mut events);
            if step % 100 == 0 {
                log += &format!("{:?}{:?}{:?}", game.player.pos, game.shells, events);
                for b in game.world.bodies() {
                    log += &format!("{:?}{:?}", b.pos, b.health);
                }
                events.clear();
            }
        }
        log
    };
    assert!(play() == play());
}

/// Every shell with every mod against every entity, in every arena, with the thing spawned
/// ahead of the skater, on top of them, or on top of a resting shell.
#[test]
fn every_combination_survives() {
    let c = catalog();
    let entities = c
        .content
        .hazards
        .iter()
        .chain(&c.content.enemies)
        .chain(&c.content.wardens);
    let mods: Vec<Option<&str>> = std::iter::once(None)
        .chain(c.content.mods.iter().map(|d| Some(d.id.as_str())))
        .collect();
    for (name, arena, spawn) in arenas(&c) {
        for def in entities.clone() {
            for kit in &c.content.shells {
                for &fitted in &mods {
                    for place in 0..3 {
                        let mut game = Game::new(arena.clone(), spawn);
                        game.set_clip_size(3);
                        for slot in 0..3 {
                            game.load_shell(slot, &c, &kit.id);
                        }
                        if let Some(id) = fitted {
                            game.add_mod(&c, id);
                        }
                        let inwards = (game.arena.center() - spawn).normalize_or(Vec2::X);
                        let mut events = Vec::new();
                        if place == 2 {
                            let s = &mut game.shells[2];
                            s.state = ShellState::Sitting;
                            s.pos = game.arena.recover(spawn + inwards * 3.0, shell::RADIUS);
                            s.age = 1.0;
                        }
                        let at = match place {
                            0 => spawn + inwards * 3.0,
                            1 => spawn,
                            _ => game.shells[2].pos,
                        };
                        game.spawn_entity(&c, &def.id, at, -inwards).unwrap();
                        let mut cleared = 0;
                        for step in 0..420u32 {
                            let input = Input {
                                move_dir: if step > 200 {
                                    inwards.perp()
                                } else {
                                    Vec2::ZERO
                                },
                                aim: Some(if step < 20 { inwards } else { -inwards }),
                                fire: step == 0 || step == 20 || step == 40,
                                recall_released: step == 150 || step == 300,
                                dash: step % 23 == 0 && step > 150,
                                ..Input::default()
                            };
                            events.clear();
                            game.step(&input, DT, &mut events);
                            cleared += events.iter().filter(|e| **e == Event::RoomCleared).count();
                            let what = || {
                                format!("{name} {} {} {fitted:?} {place} {step}", def.id, kit.id)
                            };
                            assert!(
                                game.player.pos.is_finite()
                                    && point_in_polygon(game.player.pos, &game.arena.boundary),
                                "{}: player",
                                what()
                            );
                            for s in &game.shells {
                                assert!(s.pos.is_finite() && s.vel.is_finite(), "{}", what());
                            }
                            for b in game.world.bodies() {
                                assert!(
                                    b.pos.is_finite()
                                        && point_in_polygon(b.pos, &game.arena.boundary),
                                    "{}: {} at {}",
                                    what(),
                                    b.kind,
                                    b.pos
                                );
                            }
                        }
                        assert!(cleared <= 1);
                    }
                }
            }
        }
    }
}

/// Blasts, falls, shocks and crushes finishing the room together announce it once.
#[test]
fn a_room_that_dies_all_at_once_is_cleared_once() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "amber_crystal", 0.0, 0.0);
    place(&mut game, &c, "amber_crystal", 2.0, 0.0);
    place(&mut game, &c, "chasm", -8.0, 0.0);
    place(&mut game, &c, "bell_drone", -2.0, 0.0);
    place(&mut game, &c, "bell_drone", 4.0, 0.0);
    place(&mut game, &c, "pebble_bot", -8.0, 0.0);
    place(&mut game, &c, "pebble_bot", 0.0, -2.0);
    place(&mut game, &c, "stone_sentinel", 1.0, 2.5);
    let mut events = Vec::new();
    let first = game.world.entities[0].body.uid;
    game.world.apply_damage(first, blow(1.0), &mut events);
    events.extend(run(&mut game, 2.0));
    assert!(!game.world.bodies().any(|b| b.foe), "{events:?}");
    let cleared = events.iter().filter(|e| **e == Event::RoomCleared);
    assert_eq!(cleared.count(), 1);
}

// Helpers for the targeted tests.

/// A bare 40 m square with the skater near the bottom, aim assist off and nothing able to hurt.
fn room() -> Game {
    let arena = Arena {
        boundary: points(&[(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)]),
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    game.tunables.assist_strength = 0.0;
    game.player.invuln = 1e9;
    game
}

fn place(game: &mut Game, c: &Catalog, id: &str, x: f32, y: f32) -> u32 {
    game.spawn_entity(c, id, Vec2::new(x, y), Vec2::Y).unwrap()
}

fn step(game: &mut Game, input: Input) -> Vec<Event> {
    let mut events = Vec::new();
    game.step(&input, DT, &mut events);
    events
}

fn run(game: &mut Game, secs: f32) -> Vec<Event> {
    let mut events = Vec::new();
    for _ in 0..(secs * STEP_HZ as f32).round() as u32 {
        game.step(&Input::default(), DT, &mut events);
    }
    events
}

fn fire(game: &mut Game, aim: Vec2) -> Vec<Event> {
    step(
        game,
        Input {
            fire: true,
            aim: Some(aim),
            ..Input::default()
        },
    )
}

fn rest(game: &mut Game, slot: usize, pos: Vec2) {
    let s = &mut game.shells[slot];
    s.state = ShellState::Sitting;
    s.pos = pos;
    s.prev_pos = pos;
    s.vel = Vec2::ZERO;
    s.age = 1.0;
}

fn blow(amount: f32) -> Damage {
    Damage {
        amount,
        side: Vec2::Y,
        tags: Tags::default(),
        cause: Cause::Shell,
    }
}

fn shipped() -> Content {
    Content::load(&content_root()).unwrap_or_else(|e| panic!("{e}"))
}

// Regressions.

/// The curve is set from the aim, even if the shot bounces before it leaves the muzzle.
#[test]
fn an_arc_shell_curves_the_same_way_point_blank() {
    let c = catalog();
    let drift = |player_y: f32| {
        let mut game = room();
        game.load_shell(0, &c, "arc_shell");
        game.player = Player::new(Vec2::new(0.0, player_y));
        game.player.vel = Vec2::new(10.0, 0.0);
        fire(&mut game, Vec2::NEG_Y);
        run(&mut game, 0.35);
        assert_eq!(game.shells[0].bounces, 1);
        game.shells[0].pos.x
    };
    let three_metres_off = drift(-17.0);
    let against_the_wall = drift(-19.4);
    assert!(three_metres_off > 1.0, "{three_metres_off}");
    assert!(
        against_the_wall > 1.0,
        "skating right: {three_metres_off} from 3 m off, {against_the_wall} against the wall"
    );
}

/// A chasm asked for in a corner is placed with room to skate round it.
#[test]
fn a_chasm_never_seals_off_a_corner() {
    let c = catalog();
    let arena = Arena {
        boundary: points(&[(-15.0, -11.0), (15.0, -11.0), (15.0, 11.0), (-15.0, 11.0)]),
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(-14.4, -10.4));
    let start = game.player.pos;
    game.spawn_entity(&c, "chasm", start, Vec2::Y).unwrap();
    let mut events = Vec::new();
    let mut far = 0.0f32;
    for dir in 0..64 {
        let move_dir = Vec2::from_angle(dir as f32 * std::f32::consts::TAU / 64.0);
        for i in 0..240 {
            let input = Input {
                move_dir,
                dash: i % 110 == 0,
                ..Input::default()
            };
            game.step(&input, DT, &mut events);
            far = far.max(game.player.pos.distance(start));
        }
    }
    assert!(far > 3.0, "after 128 s of skating and dashing: {far} m");
}

/// There is room between a chasm and a wall for a shell to be put back on the rim.
#[test]
fn a_shell_comes_to_rest_beside_a_chasm_by_a_wall() {
    let c = catalog();
    let mut game = room();
    place(&mut game, &c, "chasm", 0.0, 20.0);
    let chasm = game.world.bodies().next().unwrap().pos;
    rest(&mut game, 0, Vec2::new(chasm.x, 19.4));
    run(&mut game, 10.0);
    let s = &game.shells[0];
    assert!(
        s.vel == Vec2::ZERO && s.pos.distance(chasm) >= 2.2,
        "after 10 s: {} from the centre of a 2.2 m pit, moving at {}",
        s.pos.distance(chasm),
        s.vel.length()
    );
}

/// Each body takes the strength of the shortest route to it.
#[test]
fn shock_strength_does_not_depend_on_spawn_order() {
    let c = catalog();
    // The first is struck. The second and third are next to it; the fourth only to the third.
    let spots = [0.0, -1.5, 1.5, 4.5];
    let health_after = |order: [usize; 4]| {
        let mut game = room();
        let mut uids = [0; 4];
        for i in order {
            uids[i] = place(&mut game, &c, "bell_drone", spots[i], 0.0);
        }
        game.world.apply_shock(uids[0], 1.0, &mut Vec::new());
        uids.map(|uid| {
            let body = game.world.get(uid).map(|e| &e.body);
            body.filter(|b| b.alive())
                .map_or(0.0, |b| (b.health * 100.0).round() / 100.0)
        })
    };
    let wanted = [0.0, 0.4, 0.4, 0.64];
    let results = [health_after([0, 1, 2, 3]), health_after([0, 2, 1, 3])];
    assert_eq!(results, [wanted, wanted]);
}

/// Needs a conductive body with more health than the shell's damage.
#[test]
fn a_shell_flies_through_what_its_shock_shattered() {
    let c = catalog();
    let mut game = room();
    game.load_shell(0, &c, "tether_shell");
    let mut jar = Body::new("jar", Vec2::ZERO, 0.6);
    jar.tags = Tags::of(&[Tag::Breakable, Tag::Conductive]);
    jar.health = 2.0;
    let jar = game.add_prop(jar);
    fire(&mut game, Vec2::NEG_Y);
    run(&mut game, 0.45);
    assert!(game.world.get(jar).is_none(), "shattered");
    assert!(
        game.shells[0].pos.y < -1.0,
        "should have flown through, is at {}",
        game.shells[0].pos
    );
}

/// Ids are not reused, so a shell's memory of what it struck cannot apply to anything new.
#[test]
fn a_shell_strikes_new_bodies_once_the_clearing_is_emptied() {
    let mut game = room();
    game.add_target(Vec2::ZERO, Vec2::ZERO);
    fire(&mut game, Vec2::NEG_Y);
    let struck = (0..60).any(|_| {
        step(&mut game, Input::default())
            .iter()
            .any(|e| matches!(e, Event::ShellHit { .. }))
    });
    assert!(struck);
    game.world.clear();
    let fresh = game.add_target(Vec2::new(0.0, 4.0), Vec2::ZERO);
    run(&mut game, 0.3);
    assert!(
        game.world.get(fresh).unwrap().body.health < 2.0,
        "the shell is at {} and flew straight through",
        game.shells[0].pos
    );
}

/// Two immovable bodies on the skater wedge a shot against the wall.
#[test]
fn a_wedged_shell_stays_out_of_the_wall() {
    let c = catalog();
    let shape = c.content.shapes.iter().find(|s| s.id == "wide_basin");
    let mut game = Game::from_shape(shape.unwrap());
    game.player = Player::new(Vec2::new(15.399, 4.728));
    game.player.invuln = 1e9;
    game.tunables.assist_strength = 0.0;
    place(&mut game, &c, "bastion_crab", 13.599, 4.942);
    place(&mut game, &c, "bastion_crab", 13.599, 4.279);
    fire(
        &mut game,
        Vec2::from_angle(157.0 * std::f32::consts::TAU / 180.0),
    );
    let mut worst = 0.0f32;
    for _ in 0..240 {
        step(&mut game, Input::default());
        worst = worst.max(depth(&game.arena, game.shells[0].pos, shell::RADIUS));
    }
    assert!(
        worst < 0.01,
        "{worst} m inside the wall after {} bounces",
        game.shells[0].bounces
    );
}

/// Panels are placed by their whole length.
#[test]
fn a_mirror_by_a_wall_stays_on_the_floor() {
    let c = catalog();
    let mut game = room();
    let mirror = place(&mut game, &c, "prism_mirror", 25.0, 0.0);
    let ends = game.world.get(mirror).unwrap().body.ends().unwrap();
    assert!(
        ends.iter()
            .all(|&p| point_in_polygon(p, &game.arena.boundary)),
        "ends at {ends:?} on a floor that stops at x = 20"
    );
}

/// A vent that never stops would never forget which shells it had charged.
#[test]
fn a_vent_must_pause_between_puffs() {
    let mut content = shipped();
    let vent = content.hazards.iter_mut().find(|d| d.id == "thermal_vent");
    vent.unwrap().params.insert("puff_secs".into(), 3.2);
    assert!(Catalog::new(content).is_err());
}

/// Content with such numbers is refused, and a skater flung by one anyway is recovered.
#[test]
fn absurd_numbers_never_lose_the_skater() {
    let mut content = shipped();
    let crystal = content.hazards.iter_mut().find(|d| d.id == "amber_crystal");
    crystal.unwrap().body.blast.as_mut().unwrap().force = 1e30;
    assert!(Catalog::new(content).is_err());

    let mut game = room();
    game.player.vel = Vec2::splat(1e30);
    run(&mut game, 0.1);
    assert!(game.player.pos.is_finite() && game.player.vel.is_finite());
    assert!(point_in_polygon(game.player.pos, &game.arena.boundary));
}

#[test]
fn a_cluster_of_billions_is_refused() {
    let mut content = shipped();
    content.enemies[0].cluster = u32::MAX;
    // Spawning it would hang `practice::lay_out`, so only the check is tested.
    assert!(Catalog::new(content).is_err());
}

type Change = fn(&mut Content);

#[test]
fn broken_shape_geometry_is_refused() {
    use sim::content::Obstacle;
    let broken: [(&str, Change); 4] = [
        ("NaN pillar centre", |c| {
            c.shapes[0].obstacles.push(Obstacle::Pillar {
                center: (f32::NAN, 0.0),
                radius: 1.0,
                look: Default::default(),
            });
        }),
        ("NaN wall point", |c| {
            c.shapes[0].obstacles.push(Obstacle::Wall {
                points: vec![(f32::NAN, 0.0), (1.0, 0.0)],
                kind: sim::content::WallKind::Stone,
                look: Default::default(),
            });
        }),
        ("NaN entrance", |c| c.shapes[0].entrance = (f32::NAN, 0.0)),
        ("outline with no area", |c| {
            c.shapes[0].boundary = vec![(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)];
        }),
    ];
    let accepted: Vec<&str> = broken
        .into_iter()
        .filter(|(_, change)| {
            let mut content = shipped();
            change(&mut content);
            Catalog::new(content).is_ok()
        })
        .map(|(name, _)| name)
        .collect();
    assert!(accepted.is_empty(), "accepted: {accepted:?}");
}
