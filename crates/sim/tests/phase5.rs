//! Phase 5 tests: world generation, Sanctum Wardens and diegetic shield petals.

use std::path::Path;

use glam::Vec2;
use sim::arena::Arena;
use sim::content::Tag;
use sim::entity::{Cause, Damage, Outcome, Tags};
use sim::game::{Event, Game, Input, STEP_HZ};
use sim::registry::Catalog;
use sim::worldgen::{self, ArchReward, ENTRANCE_CLEARANCE, Loadout, WARDEN_INTERVAL};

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
            let a = worldgen::generate(
                &cat,
                1337,
                region,
                depth,
                depth % 2 == 1,
                &Loadout::default(),
            );
            let b = worldgen::generate(
                &cat,
                1337,
                region,
                depth,
                depth % 2 == 1,
                &Loadout::default(),
            );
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

#[test]
fn enemy_navigates_around_cover_wall_instead_of_stalling() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-14.0, -10.0),
            Vec2::new(-14.0, 10.0),
            Vec2::new(14.0, 10.0),
            Vec2::new(14.0, -10.0),
        ],
        walls: vec![sim::arena::WallSeg::new(
            Vec2::new(-2.8, 0.0),
            Vec2::new(2.8, 0.0),
            sim::content::WallKind::Stone,
        )],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 6.0));
    let crab = game
        .spawn_entity(&cat, "shield_crab", Vec2::new(0.0, -5.0), Vec2::Y)
        .unwrap();
    let mut events = Vec::new();
    for _ in 0..(STEP_HZ as usize * 4) {
        game.step(&Input::default(), DT, &mut events);
    }
    let pos = game.world.get(crab).unwrap().body.pos;
    assert!(
        pos.y > 0.0,
        "crab should route around the wall instead of stalling at y={}",
        pos.y
    );
}

#[test]
fn score_and_combo_multiply_decay_and_reset_on_hit() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-16.0, -12.0),
            Vec2::new(-16.0, 12.0),
            Vec2::new(16.0, 12.0),
            Vec2::new(16.0, -12.0),
        ],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 9.0));
    game.spawn_entity(&cat, "pebble_bot", Vec2::new(0.0, 5.5), Vec2::Y)
        .unwrap();
    game.spawn_entity(&cat, "pebble_bot", Vec2::new(0.0, 2.5), Vec2::Y)
        .unwrap();
    game.tunables.assist_strength = 0.0;

    let mut events = Vec::new();
    // Fire at both pebble bots (basic bouncy shells bounce off each kill, so fire a shot each).
    for _ in 0..2 {
        game.step(
            &Input {
                aim: Some(Vec2::NEG_Y),
                fire: true,
                ..Input::default()
            },
            DT,
            &mut events,
        );
        for _ in 0..45 {
            game.step(&Input::default(), DT, &mut events);
        }
    }
    assert_eq!(game.combo, 2);
    assert_eq!(game.best_combo, 2);
    // 100 + 100*2 + 500*2 (no-hit RoomCleared bonus at 2x combo) = 1300
    assert_eq!(game.score, 1_300);

    // Waiting out the combo window decays combo back to 0.
    for _ in 0..(STEP_HZ as usize * 5) {
        game.step(&Input::default(), DT, &mut events);
    }
    assert_eq!(game.combo, 0);

    // Taking a hit also resets an active combo.
    game.combo = 4;
    game.combo_timer = 3.0;
    game.player.invuln = 0.0;
    game.spawn_entity(&cat, "pebble_bot", game.player.pos + Vec2::X * 0.4, Vec2::Y)
        .unwrap();
    game.step(&Input::default(), DT, &mut events);
    assert_eq!(game.combo, 0);
    assert_eq!(game.combo_timer, 0.0);
}

#[test]
fn bfs_flow_field_routes_around_u_shaped_wall() {
    use sim::arena::WallSeg;
    use sim::content::WallKind;
    use sim::nav::NavField;

    let arena = Arena {
        boundary: vec![
            Vec2::new(-20.0, -16.0),
            Vec2::new(-20.0, 16.0),
            Vec2::new(20.0, 16.0),
            Vec2::new(20.0, -16.0),
        ],
        walls: vec![
            WallSeg::new(Vec2::new(-8.0, 2.0), Vec2::new(8.0, 2.0), WallKind::Stone),
            WallSeg::new(Vec2::new(-8.0, -6.0), Vec2::new(-8.0, 2.0), WallKind::Stone),
            WallSeg::new(Vec2::new(8.0, -6.0), Vec2::new(8.0, 2.0), WallKind::Stone),
        ],
        ..Arena::default()
    };
    let mut nav = NavField::default();
    nav.update(&arena, Vec2::new(0.0, 10.0));
    let dir = nav
        .direction(Vec2::new(0.0, -1.0))
        .expect("should find path out of U-trap");
    // Must head away from the closed south wall (toward -Y exit, not +Y into the wall).
    assert!(dir.y < 0.0 || dir.x.abs() > 0.3, "unexpected dir {dir}");
}

#[test]
fn wall_kinds_mirror_cracked_and_grate_behave_distinctly() {
    use sim::arena::WallSeg;
    use sim::content::WallKind;

    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        walls: vec![
            WallSeg::new(
                Vec2::new(-6.0, -6.0),
                Vec2::new(6.0, -6.0),
                WallKind::Mirror,
            ),
            WallSeg::new(Vec2::new(-6.0, 6.0), Vec2::new(6.0, 6.0), WallKind::Cracked),
            WallSeg::new(Vec2::new(10.0, -6.0), Vec2::new(10.0, 6.0), WallKind::Grate),
        ],
        ..Arena::default()
    };
    // Grate blocks bodies but lets projectiles straight through.
    assert!(
        arena
            .sweep(Vec2::new(8.0, 0.0), Vec2::new(4.0, 0.0), 0.5)
            .is_some()
    );
    assert!(
        arena
            .sweep_projectile(Vec2::new(8.0, 0.0), Vec2::new(4.0, 0.0), 0.35)
            .is_none()
    );

    let mut game = Game::new(arena, Vec2::new(0.0, 0.0));
    game.set_clip_size(3);
    game.tunables.assist_strength = 0.0;
    let mut events = Vec::new();
    // Fire north at the Mirror wall: costs 0 bounces and boosts speed!
    game.step(
        &Input {
            aim: Some(Vec2::NEG_Y),
            fire: true,
            ..Input::default()
        },
        DT,
        &mut events,
    );
    for _ in 0..40 {
        game.step(&Input::default(), DT, &mut events);
    }
    assert_eq!(
        game.shells[0].bounces, 0,
        "mirror should not spend a bounce"
    );

    // Fire south at the Cracked wall twice to shatter it open.
    for _ in 0..2 {
        events.clear();
        game.step(
            &Input {
                aim: Some(Vec2::Y),
                fire: true,
                ..Input::default()
            },
            DT,
            &mut events,
        );
        for _ in 0..50 {
            game.step(&Input::default(), DT, &mut events);
        }
    }
    assert!(
        !game.arena.walls[1].alive,
        "cracked wall should break after two shell hits"
    );
}

#[test]
fn ground_patches_ice_tar_boost_and_spike_work() {
    use sim::arena::{FloorPatch, SPIKE_ARM_SECS, SpikePhase};
    use sim::content::{GroundPatch, PatchKind};

    let arena = Arena {
        boundary: vec![
            Vec2::new(-20.0, -14.0),
            Vec2::new(-20.0, 14.0),
            Vec2::new(20.0, 14.0),
            Vec2::new(20.0, -14.0),
        ],
        patches: vec![
            FloorPatch::from_def(&GroundPatch {
                kind: PatchKind::Ice,
                center: (-8.0, 0.0),
                half: (3.0, 3.0),
                rotation_deg: 0.0,
                dir: None,
            }),
            FloorPatch::from_def(&GroundPatch {
                kind: PatchKind::Tar,
                center: (8.0, 0.0),
                half: (3.0, 3.0),
                rotation_deg: 0.0,
                dir: None,
            }),
            FloorPatch::from_def(&GroundPatch {
                kind: PatchKind::Boost,
                center: (0.0, -6.0),
                half: (2.0, 3.0),
                rotation_deg: 0.0,
                dir: Some((1.0, 0.0)),
            }),
            FloorPatch::from_def(&GroundPatch {
                kind: PatchKind::Spike,
                center: (0.0, 6.0),
                half: (2.0, 2.0),
                rotation_deg: 0.0,
                dir: None,
            }),
        ],
        ..Arena::default()
    };
    let ice = arena.surface_at(Vec2::new(-8.0, 0.0), 0.5);
    let tar = arena.surface_at(Vec2::new(8.0, 0.0), 0.5);
    let boost = arena.surface_at(Vec2::new(0.0, -6.0), 0.5);
    assert!(ice.on_ice && ice.drag_scale < 0.3);
    assert!(tar.on_tar && tar.speed_scale < 0.7);
    assert!(boost.boost_vec.x > 10.0);

    let mut game = Game::new(arena, Vec2::new(0.0, 6.0));
    let mut events = Vec::new();
    // Arm and wait for spike eruption -> should damage player standing on it.
    let steps = ((SPIKE_ARM_SECS + 0.15) * STEP_HZ as f32) as usize;
    for _ in 0..steps {
        game.step(&Input::default(), DT, &mut events);
    }
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::TrapTriggered { .. })),
        "spike trap should erupt after arm telegraph"
    );
    assert!(
        game.player.petals < 3,
        "player standing on erupting spike should take damage"
    );
    assert_ne!(game.arena.patches[3].phase, SpikePhase::Idle);
}

#[test]
fn basic_bullet_bounces_off_enemy_even_on_kill() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    game.tunables.assist_strength = 0.0;
    game.spawn_entity(&cat, "pebble_bot", Vec2::new(0.0, 3.0), Vec2::Y)
        .unwrap();

    let mut events = Vec::new();
    game.step(
        &Input {
            aim: Some(Vec2::NEG_Y),
            fire: true,
            ..Input::default()
        },
        DT,
        &mut events,
    );
    let mut bounced_after_kill = false;
    let mut killed = false;
    for _ in 0..80 {
        game.step(&Input::default(), DT, &mut events);
        if events.iter().any(|e| matches!(e, Event::Destroyed { .. })) {
            killed = true;
            if game.shells[0].vel.y > 0.0 {
                bounced_after_kill = true;
                break;
            }
        }
    }
    assert!(killed, "pebble_bot should have been destroyed");
    assert!(
        bounced_after_kill,
        "basic bouncy bullet should reflect back south even after killing the enemy"
    );
}

#[test]
fn ember_charger_winds_up_charges_and_explodes() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 6.0));
    game.spawn_entity(&cat, "ember_charger", Vec2::new(0.0, -2.0), Vec2::Y)
        .unwrap();

    let mut events = Vec::new();
    for _ in 0..(STEP_HZ as usize * 3) {
        game.step(&Input::default(), DT, &mut events);
        if events.iter().any(|e| matches!(e, Event::Blast { .. })) {
            break;
        }
    }
    assert!(
        events.iter().any(|e| matches!(e, Event::Blast { .. })),
        "ember_charger should charge and explode"
    );
    assert!(
        game.player.petals < 3,
        "charger explosion near player should cost a shield petal"
    );
}

#[test]
fn traps_and_enemy_shots_deactivate_on_room_clear() {
    use sim::arena::{FloorPatch, SpikePhase};
    use sim::content::{GroundPatch, PatchKind};
    use sim::world::Shot;

    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        patches: vec![FloorPatch::from_def(&GroundPatch {
            kind: PatchKind::Spike,
            center: (0.0, 8.0),
            half: (2.0, 2.0),
            rotation_deg: 0.0,
            dir: None,
        })],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    game.tunables.assist_strength = 0.0;
    let vent_uid = game
        .spawn_entity(&cat, "thermal_vent", Vec2::new(-6.0, 0.0), Vec2::Y)
        .unwrap();
    let foe_uid = game
        .spawn_entity(&cat, "pebble_bot", Vec2::new(0.0, 3.0), Vec2::Y)
        .unwrap();
    game.world
        .shots
        .push(Shot::new(Vec2::new(5.0, 0.0), Vec2::X * 5.0));

    let mut events = Vec::new();
    // Kill the sole foe to clear the room.
    game.step(
        &Input {
            aim: Some(Vec2::NEG_Y),
            fire: true,
            ..Input::default()
        },
        DT,
        &mut events,
    );
    for _ in 0..80 {
        game.step(&Input::default(), DT, &mut events);
    }
    assert!(game.world.cleared);
    assert!(game.world.get(foe_uid).is_none());
    assert_eq!(game.arena.patches[0].phase, SpikePhase::Disabled);
    assert!(
        !game.world.get(vent_uid).unwrap().mind.stirs_shells(),
        "thermal vent should disarm once room is cleared"
    );
    assert!(
        game.world.shots.is_empty(),
        "hostile projectiles should clear when room clears"
    );

    // Standing on the disabled spike grate afterwards must never re-arm or trigger it.
    events.clear();
    for _ in 0..(STEP_HZ as usize * 2) {
        game.step(&Input::default(), DT, &mut events);
    }
    assert_eq!(game.arena.patches[0].phase, SpikePhase::Disabled);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::TrapTriggered { .. }))
    );
}

#[test]
fn bastion_crab_exposes_three_wide_gapped_shield_plates() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 10.0));
    let uid = game
        .spawn_entity(&cat, "bastion_crab", Vec2::new(0.0, -2.0), Vec2::Y)
        .unwrap();
    let mut events = Vec::new();
    game.step(&Input::default(), DT, &mut events);
    let plates = game
        .world
        .get(uid)
        .unwrap()
        .body
        .shield_plates
        .expect("Bastion Crab should expose rotating shield plates");
    assert_eq!(plates.0, 3);
    let coverage = (plates.0 as f32 * plates.2 * 2.0) / std::f32::consts::TAU;
    assert!(
        coverage < 0.40,
        "crab shields should leave wide open windows, got {coverage:.2} coverage"
    );
}

#[test]
fn ember_charger_accelerates_like_a_fast_homing_missile_and_is_jukable() {
    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-22.0, -18.0),
            Vec2::new(-22.0, 18.0),
            Vec2::new(22.0, 18.0),
            Vec2::new(22.0, -18.0),
        ],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    let uid = game
        .spawn_entity(&cat, "ember_charger", Vec2::new(0.0, -2.0), Vec2::Y)
        .unwrap();

    let mut events = Vec::new();
    let mut max_speed = 0.0_f32;
    let mut curved_right = false;
    // Let it wind up and launch, then dash sharply right to juke its wide turn radius.
    for tick in 0..(STEP_HZ as usize * 2) {
        let input = if (72..105).contains(&tick) {
            Input {
                move_dir: Vec2::X,
                dash: tick == 72,
                ..Input::default()
            }
        } else {
            Input::default()
        };
        game.step(&input, DT, &mut events);
        if let Some(e) = game.world.get(uid) {
            let spd = e.body.vel.length();
            max_speed = max_speed.max(spd);
            if e.body.vel.x > 1.5 {
                curved_right = true;
            }
        }
        if events.iter().any(|e| matches!(e, Event::Blast { .. })) {
            break;
        }
    }
    assert!(
        max_speed > 20.0,
        "homing missile charger should hit 2x faster speed, got {max_speed}"
    );
    assert!(
        curved_right,
        "missile charger should actively home/curve toward the juking player"
    );
}

#[test]
fn prism_lancer_laser_does_not_ricochet_and_is_blocked_by_shell() {
    use sim::arena::WallSeg;
    use sim::content::WallKind;
    use sim::shell::ShellState;

    let cat = catalog();
    let arena = Arena {
        boundary: vec![
            Vec2::new(-18.0, -14.0),
            Vec2::new(-18.0, 14.0),
            Vec2::new(18.0, 14.0),
            Vec2::new(18.0, -14.0),
        ],
        walls: vec![WallSeg::new(
            Vec2::new(-8.0, -5.0),
            Vec2::new(8.0, -5.0),
            WallKind::Mirror,
        )],
        ..Arena::default()
    };
    let mut game = Game::new(arena, Vec2::new(0.0, 8.0));
    game.spawn_entity(&cat, "prism_lancer", Vec2::new(0.0, 0.0), Vec2::Y)
        .unwrap();

    // Advance until Prism Lancer charges and emits its straight non-ricocheting beam.
    let mut events = Vec::new();
    let mut saw_laser = false;
    for _ in 0..(STEP_HZ as usize * 3) {
        game.step(&Input::default(), DT, &mut events);
        if !game.world.lasers.is_empty() {
            saw_laser = true;
            assert_eq!(
                game.world.lasers.len(),
                1,
                "prism lancer laser should NOT ricochet"
            );
        }
        if game.world.lasers.iter().any(|s| s.hot) {
            break;
        }
    }
    assert!(
        saw_laser,
        "prism lancer should emit a charging/firing laser"
    );

    // Now park a player shell directly in front of the lancer: total beam length should shrink!
    game.shells[0].state = ShellState::Sitting;
    game.shells[0].pos = Vec2::new(0.0, 2.2);
    game.shells[0].vel = Vec2::ZERO;
    // Step a couple ticks right after spawning shell and compare laser distance.
    let mut blocked = false;
    for _ in 0..80 {
        // Sweep player's shell gently around the front arc where the sweeping beam passes.
        if let Some(seg) = game.world.lasers.first() {
            let dir = (seg.b - seg.a).normalize_or(Vec2::Y);
            game.shells[0].pos = seg.a + dir * 2.0;
        }
        game.step(&Input::default(), DT, &mut events);
        if !game.world.lasers.is_empty() {
            let len: f32 = game.world.lasers.iter().map(|s| s.a.distance(s.b)).sum();
            if len < 3.0 {
                blocked = true;
                break;
            }
        }
    }
    assert!(
        blocked,
        "a player shell placed across the beam should truncate/block the laser"
    );
}

#[test]
fn player_gets_extra_movespeed_when_room_is_cleared() {
    let arena = Arena {
        boundary: vec![
            Vec2::new(-24.0, -16.0),
            Vec2::new(-24.0, 16.0),
            Vec2::new(24.0, 16.0),
            Vec2::new(24.0, -16.0),
        ],
        ..Arena::default()
    };
    let mut normal = Game::new(arena.clone(), Vec2::ZERO);
    let mut cleared = Game::new(arena, Vec2::ZERO);
    cleared.world.cleared = true;
    let mut events = Vec::new();
    let run_right = Input {
        move_dir: Vec2::X,
        ..Input::default()
    };
    for _ in 0..45 {
        normal.step(&run_right, DT, &mut events);
        cleared.step(&run_right, DT, &mut events);
    }
    assert!(
        cleared.player.pos.x > normal.player.pos.x * 1.25,
        "room-clear haste should noticeably increase move speed ({} vs {})",
        cleared.player.pos.x,
        normal.player.pos.x
    );
}

#[test]
fn clearings_start_gentle_and_fill_out_as_the_clip_grows() {
    let cat = catalog();
    for region in 0..3 {
        for seed in 0..24 {
            let plan = worldgen::generate(&cat, seed, region, 0, false, &Loadout::default());
            let foes: Vec<&str> = plan
                .spawns
                .iter()
                .map(|(id, ..)| id.as_str())
                .filter(|id| cat.entity_def(id).is_some_and(|(_, foe)| foe))
                .collect();
            assert!(
                foes.iter()
                    .all(|&id| id == "pebble_bot" || id == "stone_sentinel"),
                "first clearing holds a late enemy: {foes:?}"
            );
            // Two squads at most, and a pebble herd is only three strong this early.
            assert!(foes.len() <= 6, "{foes:?}");
        }
    }
    let count = |depth: u32| -> usize {
        (0..24)
            .map(|seed| {
                worldgen::generate(&cat, seed, 0, depth, false, &Loadout::default())
                    .spawns
                    .iter()
                    .filter(|(id, ..)| cat.entity_def(id).is_some_and(|(_, foe)| foe))
                    .count()
            })
            .sum()
    };
    assert!(count(0) < count(4) && count(4) < count(8) && count(8) < count(12));

    let mut game = Game::from_shape(&cat.content.shapes[0]);
    worldgen::populate(
        &mut game,
        &cat,
        &worldgen::generate(&cat, 1, 0, 0, false, &Loadout::default()),
    );
    assert_eq!(game.world.tempo.0, sim::progression::tempo(0));
    game.reset_play(game.spawn());
    assert_eq!(game.world.tempo.0, sim::progression::tempo(0));
}

#[test]
fn doors_never_repeat_and_offer_what_has_not_been_tried_first() {
    let cat = catalog();
    let shells: Vec<String> = cat.content.shells.iter().map(|d| d.id.clone()).collect();
    let mods: Vec<String> = cat.content.mods.iter().map(|d| d.id.clone()).collect();
    // Every history from nothing tried to everything tried, with up to everything in hand.
    for tried in 0..=shells.len() {
        for held in 0..=tried {
            let loadout = Loadout {
                equipped: shells[..tried].iter().cloned().collect(),
                held: shells[..held].iter().cloned().collect(),
                mods: mods[..2].iter().cloned().collect(),
            };
            for seed in 0..12 {
                // Depth 5 is a Warden, whose doors offer mods.
                for depth in [0, 3, WARDEN_INTERVAL] {
                    let plan = worldgen::generate(&cat, seed, 0, depth, false, &loadout);
                    let ids: Vec<&String> = plan
                        .archways
                        .iter()
                        .map(|a| match &a.reward {
                            ArchReward::Shell(id) | ArchReward::Mod(id) => id,
                        })
                        .collect();
                    let doors = ids.len();
                    assert!(doors >= 2);
                    for (i, id) in ids.iter().enumerate() {
                        assert!(!ids[..i].contains(id), "{ids:?} repeats");
                    }
                    let among = |set: &std::collections::BTreeSet<String>| {
                        ids.iter().filter(|&&id| set.contains(id)).count()
                    };
                    if plan.is_warden {
                        let unfitted = mods.len() - loadout.mods.len();
                        assert_eq!(doors - among(&loadout.mods), doors.min(unfitted));
                        continue;
                    }
                    let untried = shells.len() - tried;
                    assert_eq!(doors - among(&loadout.equipped), doors.min(untried));
                    let not_held = shells.len() - held;
                    assert_eq!(among(&loadout.held), doors.saturating_sub(not_held));
                }
            }
        }
    }
}
