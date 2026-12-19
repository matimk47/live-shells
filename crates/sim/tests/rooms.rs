//! Every room, with every setpiece in every plot and both ways round, holds up: nothing wedges,
//! every doorway and post can be reached, and the clutter only ever breaks.

use std::path::Path;

use glam::Vec2;
use sim::arena::{Arena, WALL_HALF_THICKNESS};
use sim::collision::closest_on_segment;
use sim::content::{DecorKind, MAX_PONDS, Obstacle, Purpose, ShapeDefinition};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::layout::compose;
use sim::nav::NavField;
use sim::props::Prop;
use sim::registry::Catalog;
use sim::tuning::arena as rules;
use sim::worldgen::{self, ENTRANCE_CLEARANCE, Loadout, WARDEN_INTERVAL};

const DT: f32 = 1.0 / STEP_HZ as f32;
/// What the floor shader holds (`src/shading`).
const SHADER_EDGES: usize = 64;
const SHADER_POSTS: usize = 16;

fn catalog() -> Catalog {
    Catalog::load(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/content"
    )))
    .expect("shipped content loads cleanly")
}

/// Every way every room can come out.
fn variants(c: &Catalog) -> Vec<(String, ShapeDefinition)> {
    let mut all = Vec::new();
    for room in &c.content.shapes {
        let most = room.plots.iter().map(|p| p.stamps.len()).max().unwrap_or(1);
        let flips: &[bool] = if room.mirror {
            &[false, true]
        } else {
            &[false]
        };
        for &flip in flips {
            for pick in 0..most {
                let built = compose(room, flip, |plot| {
                    let id = &plot.stamps[pick % plot.stamps.len()];
                    c.content.stamps.iter().find(|s| &s.id == id)
                });
                all.push((format!("{} flip={flip} pick={pick}", room.id), built));
            }
        }
    }
    all
}

/// An obstacle as thickened segments; a pillar is a segment of no length.
fn solid(obstacle: &Obstacle) -> (Vec<[Vec2; 2]>, f32) {
    match obstacle {
        Obstacle::Pillar { center, radius, .. } => (vec![[Vec2::from(*center); 2]], *radius),
        Obstacle::Wall { points, .. } => (
            points
                .windows(2)
                .map(|p| [Vec2::from(p[0]), Vec2::from(p[1])])
                .collect(),
            WALL_HALF_THICKNESS,
        ),
    }
}

/// The nearest two sets of segments come, which for segments that do not cross is at an end.
fn closest(a: &[[Vec2; 2]], b: &[[Vec2; 2]]) -> f32 {
    let mut least = f32::MAX;
    for &[p, q] in a {
        for &[r, s] in b {
            for (end, seg) in [(p, [r, s]), (q, [r, s]), (r, [p, q]), (s, [p, q])] {
                least = least.min(closest_on_segment(end, seg[0], seg[1]).distance(end));
            }
        }
    }
    least
}

#[test]
fn nothing_in_any_room_can_wedge_the_skater_or_block_a_door() {
    let c = catalog();
    let mut found = Vec::new();
    for (name, room) in variants(&c) {
        let arena = Arena::from_shape(&room);
        let edges: Vec<_> = arena.edges().collect();
        let solids: Vec<_> = room.obstacles.iter().map(solid).collect();
        for (i, (segments, half)) in solids.iter().enumerate() {
            let gap = closest(segments, &edges) - half;
            if gap < rules::MIN_OBSTACLE_GAP - 0.01 {
                found.push(format!(
                    "{name}: obstacle at {} is {gap:.2} from the outline",
                    segments[0][0]
                ));
            }
            for (other, other_half) in solids.iter().skip(i + 1) {
                let gap = closest(segments, other) - half - other_half;
                if gap < rules::MIN_OBSTACLE_GAP - 0.01 {
                    found.push(format!(
                        "{name}: obstacles at {} and {} are {gap:.2} apart",
                        segments[0][0], other[0][0]
                    ));
                }
            }
        }
        let half_door = rules::MIN_DOORWAY / 2.0;
        for &door in std::iter::once(&room.entrance).chain(&room.exits) {
            let door = Vec2::from(door);
            let fits = edges.iter().any(|&[a, b]| {
                closest_on_segment(door, a, b).distance(door) < 1e-3
                    && door.distance(a) >= half_door
                    && door.distance(b) >= half_door
            });
            if !fits {
                found.push(format!("{name}: no room for a doorway at {door}"));
            }
            for (segments, half) in &solids {
                if closest(segments, &[[door; 2]]) - half < half_door {
                    found.push(format!("{name}: doorway {door} is blocked"));
                }
            }
        }
        let segments = edges.len() + arena.walls.len();
        if segments > SHADER_EDGES || arena.pillars.len() > SHADER_POSTS {
            found.push(format!("{name}: more than the floor shader holds"));
        }
        if room.water.len() > MAX_PONDS {
            found.push(format!("{name}: {} ponds", room.water.len()));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// How far a hazard reaches from its middle, and whether it is a drop to be walked round.
fn reach(c: &Catalog, id: &str) -> (f32, bool) {
    let (body, mind) = c.entity(id, Vec2::ZERO).expect("a known hazard");
    let drop = mind.drop_radius(&body).is_some();
    (body.radius + body.half_length + mind.clearance(), drop)
}

#[test]
fn everything_stands_on_open_floor_and_can_be_walked_to() {
    let c = catalog();
    let mut found = Vec::new();
    for (name, room) in variants(&c) {
        if room.purpose == Purpose::Practice {
            continue;
        }
        let arena = Arena::from_shape(&room);
        let entrance = Vec2::from(room.entrance);
        let start = Game::from_shape(&room).spawn();

        // Ways through must not rely on a pit, nor on a spot that may turn out to hold one.
        let mut walked = arena.clone();
        for item in &room.hazards {
            let (reach, drop) = reach(&c, &item.hazard);
            if drop {
                walked.pillars.push((item.at.into(), reach - 0.5));
            }
        }
        let widest_drop = c
            .content
            .hazards
            .iter()
            .map(|d| reach(&c, &d.id))
            .filter(|&(_, drop)| drop)
            .fold(f32::MAX, |least, (reach, _)| least.min(reach));
        for spot in room
            .spots
            .iter()
            .filter(|s| s.tag.is_none() && s.room >= widest_drop)
        {
            walked.pillars.push((spot.at.into(), widest_drop - 0.5));
        }
        let mut nav = NavField::default();
        nav.update(&walked, start);
        for post in &room.posts {
            let at = Vec2::from(post.at);
            if !walked.is_free(at, 1.2) {
                found.push(format!("{name}: post {at} is crowded"));
            }
            if at.distance(entrance) < ENTRANCE_CLEARANCE + 1.5 {
                found.push(format!("{name}: post {at} is by the entrance"));
            }
            if !nav.reaches(at) {
                found.push(format!("{name}: post {at} cannot be walked to"));
            }
        }
        for &exit in &room.exits {
            let inside = Vec2::from(exit) + Vec2::Y * 2.0;
            if !nav.reaches(inside) {
                found.push(format!("{name}: exit {inside} cannot be walked to"));
            }
        }
        for item in &room.hazards {
            let at = Vec2::from(item.at);
            let (reach, _) = reach(&c, &item.hazard);
            if !arena.is_free(at, reach) || at.distance(entrance) < 6.0 {
                found.push(format!("{name}: {} at {at} has no room", item.hazard));
            }
        }
        for spot in &room.spots {
            let at = Vec2::from(spot.at);
            if !arena.is_free(at, spot.room) || at.distance(entrance) < 6.0 {
                found.push(format!("{name}: spot {at} has no room"));
            }
            if !c.content.hazards.iter().any(|d| {
                reach(&c, &d.id).0 <= spot.room && spot.tag.is_none_or(|t| d.tags.contains(&t))
            }) {
                found.push(format!("{name}: nothing fits spot {at}"));
            }
        }
        if room.purpose == Purpose::Sanctum {
            continue;
        }
        if room.posts.len() < 8 {
            found.push(format!("{name}: only {} posts", room.posts.len()));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn clutter_overlaps_nothing() {
    let c = catalog();
    let mut found = Vec::new();
    for (name, room) in variants(&c) {
        let arena = Arena::from_shape(&room);
        let start = Game::from_shape(&room).spawn();
        for (i, decor) in room.decor.iter().enumerate() {
            let at = Vec2::from(decor.at);
            let radius = decor.kind.radius();
            let mut clash =
                |what: &str| found.push(format!("{name}: {:?} at {at} {what}", decor.kind));
            // A stall's awning is wide; its posts are not.
            if !arena.is_free(at, radius.min(0.8) * 0.7) {
                clash("is in a wall");
            }
            if at.distance(start) < radius + 1.5 {
                clash("is where the skater comes in");
            }
            if room
                .exits
                .iter()
                .any(|&e| at.distance(e.into()) < radius + 2.5)
            {
                clash("is in a doorway");
            }
            if room.decor[..i]
                .iter()
                .any(|d| at.distance(d.at.into()) < (radius + d.kind.radius()) * 0.75)
            {
                clash("overlaps other clutter");
            }
            if room
                .posts
                .iter()
                .any(|p| at.distance(p.at.into()) < radius + 0.8)
            {
                clash("is on a post");
            }
            if room
                .hazards
                .iter()
                .any(|h| at.distance(h.at.into()) < radius + reach(&c, &h.hazard).0 - 0.2)
            {
                clash("is on a hazard");
            }
            if room
                .spots
                .iter()
                .any(|s| at.distance(s.at.into()) < radius + s.room.min(2.2) - 0.2)
            {
                clash("is on a hazard spot");
            }
        }
    }
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn every_region_has_enough_rooms_and_every_warden_a_hall() {
    let c = catalog();
    for region in &c.content.regions {
        let chambers = region
            .pools
            .shapes
            .iter()
            .filter_map(|w| c.content.shapes.iter().find(|s| s.id == w.id))
            .filter(|s| s.purpose == Purpose::Chamber)
            .count();
        assert!(chambers >= 4, "{}: only {chambers} rooms", region.id);
    }
    for warden in &c.content.wardens {
        assert!(
            c.content
                .shapes
                .iter()
                .any(|s| s.purpose == Purpose::Sanctum && s.wardens.contains(&warden.id)),
            "{} has no hall",
            warden.id
        );
    }
}

#[test]
fn plans_open_on_a_threshold_never_repeat_a_room_and_keep_foes_off_the_door() {
    let c = catalog();
    let purpose = |id: &str| {
        c.content
            .shapes
            .iter()
            .find(|s| s.id == id)
            .unwrap()
            .purpose
    };
    let loadout = Loadout::default();
    for seed in [1, 2, 3, 0x11FE_54E1, u64::MAX] {
        for region in 0..c.content.regions.len() {
            let mut before: Vec<String> = Vec::new();
            for depth in 0..20 {
                let mut here = Vec::new();
                for risky in [false, true] {
                    let plan = worldgen::generate(&c, seed, region, depth, risky, &loadout);
                    let at = format!(
                        "seed {seed} region {region} depth {depth} {}",
                        plan.shape_id
                    );
                    let expected = if depth == 0 {
                        Purpose::Threshold
                    } else if depth % WARDEN_INTERVAL == 0 {
                        Purpose::Sanctum
                    } else {
                        Purpose::Chamber
                    };
                    assert_eq!(purpose(&plan.shape_id), expected, "{at}");
                    if expected == Purpose::Chamber {
                        assert!(!before.contains(&plan.shape_id), "{at} repeats");
                    }
                    let mut game = Game::from_shape(&plan.room);
                    worldgen::populate(&mut game, &c, &plan);
                    let entrance = Vec2::from(plan.room.entrance);
                    let foes: Vec<_> = game.world.bodies().filter(|b| b.foe).collect();
                    assert!(!foes.is_empty(), "{at}: nothing to fight");
                    for foe in foes {
                        let gap = foe.pos.distance(entrance);
                        assert!(gap >= ENTRANCE_CLEARANCE, "{at}: {} {gap} away", foe.kind);
                        assert!(
                            game.arena.is_free(foe.pos, foe.radius * 0.9),
                            "{at}: {}",
                            foe.kind
                        );
                    }
                    let again = worldgen::generate(&c, seed, region, depth, risky, &loadout);
                    assert_eq!(
                        format!("{:?}", plan.room),
                        format!("{:?}", again.room),
                        "{at}"
                    );
                    assert_eq!(plan.spawns, again.spawns, "{at}");
                    here.push(plan.shape_id);
                }
                before = here;
            }
        }
    }
}

#[test]
fn a_seed_changes_how_a_room_is_furnished() {
    let c = catalog();
    let loadout = Loadout::default();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let plan = worldgen::generate_in(&c, seed, 0, 2, false, &loadout, Some("bazaar"));
        seen.insert(format!("{:?}", plan.room));
    }
    assert!(seen.len() >= 12, "only {} bazaars", seen.len());
}

/// An open room with the clutter given.
fn yard(decor: &[(DecorKind, Vec2)]) -> Game {
    let arena = Arena {
        boundary: [(-20.0, -20.0), (-20.0, 20.0), (20.0, 20.0), (20.0, -20.0)]
            .map(Vec2::from)
            .to_vec(),
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 10.0));
    game.world.props = decor
        .iter()
        .map(|&(kind, pos)| Prop {
            kind,
            pos,
            turn: 0.0,
            broken: false,
        })
        .collect();
    game.tunables.assist_strength = 0.0;
    game
}

fn play(game: &mut Game, secs: f32, input: Input) -> Vec<Event> {
    let mut events = Vec::new();
    for step in 0..(secs * STEP_HZ as f32) as u32 {
        let mut now = input;
        now.fire &= step == 0;
        game.step(&now, DT, &mut events);
    }
    events
}

fn broken(events: &[Event]) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, Event::PropBroken { .. }))
        .count()
}

#[test]
fn a_shell_smashes_clutter_and_flies_on_as_if_it_were_not_there() {
    let shot = Input {
        aim: Some(Vec2::NEG_Y),
        fire: true,
        ..Input::default()
    };
    let line = [
        (DecorKind::Pot, Vec2::new(0.0, 9.1)),
        (DecorKind::Crate, Vec2::new(0.0, 2.0)),
        (DecorKind::Stall, Vec2::new(0.0, -2.0)),
    ];
    let mut with = yard(&line);
    let mut without = yard(&[]);
    let events = play(&mut with, 0.6, shot);
    play(&mut without, 0.6, shot);
    assert_eq!(broken(&events), 3, "{events:?}");
    assert_eq!(with.shells[0].pos, without.shells[0].pos);
    assert_eq!(with.shells[0].vel, without.shells[0].vel);
    assert!(with.world.props.iter().all(|p| p.broken));
}

#[test]
fn skating_smashes_clutter_and_creeping_past_does_not() {
    let pot = [(DecorKind::Pot, Vec2::new(0.0, 6.0))];
    let mut slow = yard(&pot);
    let creep = Input {
        move_dir: Vec2::NEG_Y * 0.25,
        ..Input::default()
    };
    assert_eq!(broken(&play(&mut slow, 3.0, creep)), 0);
    let mut fast = yard(&pot);
    let skate = Input {
        move_dir: Vec2::NEG_Y,
        ..Input::default()
    };
    assert_eq!(broken(&play(&mut fast, 1.0, skate)), 1);
    assert!(fast.player.pos.y < 5.0, "clutter must not stop the skater");
}

#[test]
fn a_blast_takes_the_clutter_round_it_once() {
    let c = catalog();
    let mut game = yard(&[
        (DecorKind::Amphora, Vec2::new(2.0, -5.0)),
        (DecorKind::Barrel, Vec2::new(-2.5, -5.0)),
        (DecorKind::Barrel, Vec2::new(12.0, -5.0)),
    ]);
    let crystal = game
        .spawn_entity(&c, "amber_crystal", Vec2::new(0.0, -5.0), Vec2::Y)
        .unwrap();
    let mut events = Vec::new();
    let damage = sim::entity::Damage {
        amount: 5.0,
        side: Vec2::Y,
        tags: Default::default(),
        cause: sim::entity::Cause::Shell,
    };
    game.world.apply_damage(crystal, damage, &mut events);
    events.extend(play(&mut game, 1.0, Input::default()));
    assert_eq!(broken(&events), 2, "{events:?}");
    assert!(!game.world.props[2].broken);
}

#[test]
fn clutter_draws_no_aim() {
    let mut game = yard(&[(DecorKind::Statue, Vec2::new(0.8, 0.0))]);
    game.tunables.assist_strength = 1.0;
    game.player.aim = Vec2::NEG_Y;
    assert_eq!(game.shot_direction(), Vec2::NEG_Y);
}

#[test]
fn a_room_opens_with_its_clutter_whole() {
    let c = catalog();
    let plan = worldgen::generate_in(&c, 7, 0, 3, false, &Loadout::default(), Some("crypt"));
    let game = Game::from_shape(&plan.room);
    assert_eq!(game.world.props.len(), plan.room.decor.len());
    assert!(game.world.props.len() > 10);
    assert!(game.world.props.iter().all(|p| !p.broken));
}
