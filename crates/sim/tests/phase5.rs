//! Phase 5 tests: world generation, Sanctum Wardens and diegetic shield petals.

use std::path::Path;

use glam::Vec2;
use sim::arena::Arena;
use sim::content::Tag;
use sim::entity::{Cause, Damage, Outcome, Tags};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::registry::Catalog;
use sim::worldgen::{self, ArchReward, ENTRANCE_CLEARANCE, WARDEN_INTERVAL};

const DT: f32 = 1.0 / STEP_HZ as f32;

fn catalog() -> Catalog {
    Catalog::load(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/content"
    )))
    .expect("shipped content loads cleanly")
}

#[test]
fn worldgen_is_deterministic_safe_and_schedules_wardens() {
    let cat = catalog();
    assert_eq!(cat.content.regions.len(), 3);
    assert!(cat.content.shapes.len() >= 4);
    assert!(cat.content.stamps.len() >= 4);
    assert_eq!(cat.content.wardens.len(), 3);

    for region in 0..3 {
        for depth in 0..8 {
            let a = worldgen::generate(&cat, 1337, region, depth, depth % 2 == 1);
            let b = worldgen::generate(&cat, 1337, region, depth, depth % 2 == 1);
            assert_eq!(a.shape_id, b.shape_id);
            assert_eq!(a.spawns.len(), b.spawns.len());
            assert_eq!(a.is_warden, depth > 0 && depth % WARDEN_INTERVAL == 0);

            let shape = cat
                .content
                .shapes
                .iter()
                .find(|s| s.id == a.shape_id)
                .unwrap();
            let entrance = Vec2::from(shape.entrance);
            for (id, pos, _) in &a.spawns {
                let (_, is_foe) = cat.entity_def(id).unwrap();
                if is_foe && !a.is_warden {
                    assert!(
                        pos.distance(entrance) >= ENTRANCE_CLEARANCE - 0.05,
                        "foe {id} spawned too close to entrance: {}",
                        pos.distance(entrance)
                    );
                }
            }
            if a.archways.len() >= 2 {
                assert!(a.archways.iter().any(|x| !x.risky));
                assert!(a.archways.iter().any(|x| x.risky));
            }
            if a.is_warden {
                assert!(
                    a.archways
                        .iter()
                        .all(|x| matches!(x.reward, ArchReward::Mod(_))
                            && x.next_region == (region + 1) % 3)
                );
            }
        }
    }
}

#[test]
fn bastion_crab_plates_block_light_shots_but_heavy_breaks_through() {
    let cat = catalog();
    let arena = Arena::from_shape(&cat.content.shapes[0]);
    let mut game = Game::new(arena, Vec2::new(0.0, 9.0));
    let uid = game
        .spawn_entity(&cat, "bastion_crab", Vec2::ZERO, Vec2::X)
        .unwrap();

    // Right along plate 0 (angle 0 -> +X) should deflect a light shell hit.
    let light = Damage {
        amount: 2.0,
        side: Vec2::X,
        tags: Tags::default(),
        cause: Cause::Shell,
    };
    let mut events = Vec::new();
    let out = game.world.apply_damage(uid, light, &mut events);
    assert_eq!(out, Outcome::Deflected);

    // Heavy blow gets through even on a plated arc.
    let heavy = Damage {
        amount: 2.0,
        side: Vec2::X,
        tags: Tags::of(&[Tag::Heavy]),
        cause: Cause::Shell,
    };
    let out = game.world.apply_damage(uid, heavy, &mut events);
    assert_eq!(out, Outcome::Damaged);

    // Gap at 45° (between 4 plates spaced every 90°) lets light shots through.
    let gap = Damage {
        amount: 2.0,
        side: Vec2::from_angle(std::f32::consts::FRAC_PI_4),
        tags: Tags::default(),
        cause: Cause::Shell,
    };
    assert_eq!(
        game.world.apply_damage(uid, gap, &mut events),
        Outcome::Damaged
    );
}

#[test]
fn twin_pendulums_revive_alone_and_clear_when_both_down() {
    let cat = catalog();
    let arena = Arena::from_shape(&cat.content.shapes[0]);
    let mut game = Game::new(arena, Vec2::new(0.0, 9.0));
    let a = game
        .spawn_entity(&cat, "twin_pendulums", Vec2::new(-4.0, -3.0), Vec2::Y)
        .unwrap();
    let b = game
        .spawn_entity(&cat, "twin_pendulums", Vec2::new(4.0, -3.0), Vec2::Y)
        .unwrap();

    let mut events = Vec::new();
    // First step arms `respawn_secs` inside TwinPendulum::step.
    game.step(&Input::default(), DT, &mut events);
    let lethal = Damage {
        amount: 20.0,
        side: Vec2::Y,
        tags: Tags::of(&[Tag::Heavy]),
        cause: Cause::Shell,
    };
    game.world.apply_damage(a, lethal, &mut events);
    assert!(
        !game.world.cleared,
        "must not clear while second bell lives"
    );

    // Wait past revive_secs (4.5s) -> bell A reforms.
    for _ in 0..(STEP_HZ as usize * 5) {
        game.step(&Input::default(), DT, &mut events);
    }
    assert!(
        game.world.get(a).unwrap().body.alive(),
        "lone downed bell must revive"
    );

    // Down both simultaneously -> clears cleanly!
    game.world.apply_damage(a, lethal, &mut events);
    game.world.apply_damage(b, lethal, &mut events);
    events.clear();
    game.step(&Input::default(), DT, &mut events);
    assert!(game.world.cleared);
    assert!(events.contains(&Event::RoomCleared));
}

#[test]
fn prism_weaver_telegraphs_and_fires_three_shot_fan() {
    let cat = catalog();
    let arena = Arena::from_shape(&cat.content.shapes[0]);
    let mut game = Game::new(arena, Vec2::new(0.0, 9.0));
    game.spawn_entity(&cat, "prism_weaver", Vec2::new(0.0, -4.0), Vec2::Y)
        .unwrap();

    let mut saw_shots = false;
    let mut events = Vec::new();
    for _ in 0..(STEP_HZ as usize * 4) {
        game.step(&Input::default(), DT, &mut events);
        if game.world.shots.len() >= 3 {
            saw_shots = true;
            break;
        }
    }
    assert!(saw_shots, "prism weaver should fire a 3-shot fan");
}

#[test]
fn shield_petals_break_on_hits_and_regrow_on_clean_clear() {
    let cat = catalog();
    let arena = Arena::from_shape(&cat.content.shapes[0]);
    let mut game = Game::new(arena, Vec2::new(0.0, 9.0));
    let mut events = Vec::new();
    assert_eq!(game.player.petals, 3);

    game.player.hurt(Vec2::ZERO, &mut events);
    assert_eq!(game.player.petals, 2);
    assert!(events.contains(&Event::PetalLost { remaining: 2 }));

    // Clear a fresh room without taking a hit -> regrows 1 petal.
    let foe = game
        .spawn_entity(&cat, "pebble_bot", Vec2::new(0.0, -4.0), Vec2::Y)
        .unwrap();
    game.took_hit_this_room = false;
    let lethal = Damage {
        amount: 20.0,
        side: Vec2::Y,
        tags: Tags::of(&[Tag::Heavy]),
        cause: Cause::Shell,
    };
    events.clear();
    game.world.apply_damage(foe, lethal, &mut events);
    game.step(&Input::default(), DT, &mut events);
    assert_eq!(game.player.petals, 3);
    assert!(events.contains(&Event::PetalRegrown { count: 3 }));

    // Shattering all 3 petals emits RunLost.
    for _ in 0..3 {
        game.player.invuln = 0.0;
        game.player.hurt(Vec2::ZERO, &mut events);
    }
    assert_eq!(game.player.petals, 0);
    assert!(events.contains(&Event::RunLost));
}
