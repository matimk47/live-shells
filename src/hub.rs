//! Diegetic Hub ("The Sanctum Courtyard"): the doors into each mode, challenge seal braziers,
//! achievement gallery, leaderboard podium, profile mirror shrine, the practice hall, and
//! weathered -> repaired progression visuals driven by `ProfileData`.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::modes::{ChallengeSeal, GameMode, SealSet, daily_seals, daily_shells};
use sim::registry::Catalog;

use crate::GameContent;
use crate::achievements::{self, ACHIEVEMENTS, Reward};
use crate::archways::{COURT_HEIGHT, SPRING, arch_trim, reward_color, stone_arch};
use crate::mesh::{Faces, Model, arc, profile};
use crate::persistence::{self, RunSave};
use crate::profiles::ProfileStore;
use crate::session::{
    Destination, GATE_IN_SECS, GATE_SLIDE_SECS, GateEntry, RunPhase, Session, TransitionPhase,
    today,
};
use crate::shading::{
    EditionKind, EditionMat, FxMat, FxMode, Surface, make_edition_mat, make_fx_mat,
};
use crate::style::{DayCycle, Style};
use crate::ui::{LoadoutOpen, MenuPage, Panel, Paused, StagedMenu};
use crate::vfx::{ParticleStore, Shake};

// Courtyard station positions (world XZ; north is -Z, south is +Z).
// All sit well clear of the central figure-8 title path (`x: ±6.2, z: -1.6..+3.2`).
const LEADERBOARD_POS: Vec2 = Vec2::new(-18.0, 0.0);
const PROFILE_MIRROR_POS: Vec2 = Vec2::new(0.0, 13.4);
const PRACTICE_POST_POS: Vec2 = Vec2::new(-10.5, 11.2);
const PRACTICE_DOOR_POS: Vec2 = Vec2::new(-24.5, 6.5);
const GALLERY_POS: Vec2 = Vec2::new(-15.4, -6.2);
/// The middle of the Challenge Seals' corner, out of the way of every door.
const SEALS_POS: Vec2 = Vec2::new(15.8, 10.2);
/// An arc round `SEALS_POS`, open towards the middle of the courtyard.
const BRAZIER_POSITIONS: [Vec2; 4] = [
    Vec2::new(16.7, 8.9),
    Vec2::new(17.4, 10.3),
    Vec2::new(16.5, 11.6),
    Vec2::new(14.9, 11.5),
];
const TROPHY_POSITIONS: [Vec2; 3] = [
    Vec2::new(-18.0, -6.2),
    Vec2::new(-15.4, -6.2),
    Vec2::new(-12.8, -6.2),
];
/// Achievements it takes to light each relic in the gallery.
const RELIC_GOALS: [usize; 3] = [5, 20, 40];
const LANTERN_POSITIONS: [Vec2; 7] = [
    Vec2::new(-16.5, -10.5),
    Vec2::new(16.5, -10.5),
    // Either side of the way into the practice hall.
    Vec2::new(-21.8, 2.0),
    Vec2::new(-21.8, 11.0),
    Vec2::new(20.2, 6.2),
    Vec2::new(-7.5, 15.6),
    Vec2::new(7.5, 15.6),
];
const FOUNTAIN_POSITIONS: [Vec2; 2] = [Vec2::new(-7.4, -4.8), Vec2::new(7.4, -4.8)];

const INTERACT_RADIUS: f32 = 3.2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Mode(GameMode),
    Resume,
}

/// A door out of the courtyard. Its front faces local +Z, turned by `yaw`.
struct Door {
    way: Way,
    name: &'static str,
    blurb: &'static str,
    pos: Vec2,
    yaw: f32,
    scale: f32,
    theme: Color,
    accent: Color,
}

const DOORS: [Door; 6] = [
    Door {
        way: Way::Mode(GameMode::Endless),
        name: "ENDLESS",
        blurb: "No end · a boss every 5 chambers",
        pos: Vec2::new(0.0, -14.2),
        yaw: 0.0,
        scale: 1.15,
        theme: Color::srgb(0.22, 0.90, 0.84),
        accent: Color::srgb(0.84, 1.0, 0.98),
    },
    Door {
        way: Way::Resume,
        name: "RESUME",
        blurb: "Carry on your saved Endless run",
        pos: Vec2::new(11.5, -12.0),
        yaw: -0.55,
        scale: 0.96,
        theme: Color::srgb(1.0, 0.68, 0.28),
        accent: Color::srgb(1.0, 0.94, 0.72),
    },
    Door {
        way: Way::Mode(GameMode::Ascent),
        name: "ASCENT",
        blurb: "20 chambers, the last one a boss",
        pos: Vec2::new(-11.5, -12.0),
        yaw: 0.55,
        scale: 0.96,
        theme: Color::srgb(0.95, 0.78, 0.34),
        accent: Color::srgb(1.0, 0.95, 0.76),
    },
    Door {
        way: Way::Mode(GameMode::Gauntlet),
        name: "BOSS GAUNTLET",
        blurb: "6 bosses in a row",
        pos: Vec2::new(17.8, -3.0),
        yaw: -FRAC_PI_2,
        scale: 0.84,
        theme: Color::srgb(0.95, 0.42, 0.42),
        accent: Color::srgb(1.0, 0.82, 0.66),
    },
    Door {
        way: Way::Mode(GameMode::Blitz),
        name: "BLITZ",
        blurb: "10 chambers · combos fade fast",
        pos: Vec2::new(17.8, 3.0),
        yaw: -FRAC_PI_2,
        scale: 0.84,
        theme: Color::srgb(0.45, 0.76, 1.0),
        accent: Color::srgb(0.84, 0.96, 1.0),
    },
    Door {
        way: Way::Mode(GameMode::Daily),
        name: "DAILY",
        blurb: "Today's 10 chambers, same for everyone",
        pos: Vec2::new(10.5, 11.2),
        yaw: PI + 0.55,
        scale: 0.78,
        theme: Color::srgb(0.98, 0.80, 0.30),
        accent: Color::srgb(1.0, 0.96, 0.78),
    },
];

impl Door {
    /// Unit direction out of the front of the door.
    fn front(&self) -> Vec2 {
        Vec2::new(self.yaw.sin(), self.yaw.cos())
    }

    /// Whether the skater at `at` is in the doorway.
    fn holds(&self, at: Vec2) -> bool {
        let front = self.front();
        let local = at - self.pos;
        let across = local.dot(Vec2::new(front.y, -front.x));
        let out = local.dot(front);
        across.abs() < 1.5 * self.scale && out > -0.8 * self.scale && out < 0.75 * self.scale
    }
}

/// What Hub station the skater is currently standing at, if any.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum HubFocus {
    #[default]
    None,
    ProfileMirror,
    Leaderboard,
    SealsAltar,
    Gallery,
}

/// A name floating over something in the courtyard.
#[derive(Debug, Clone, PartialEq)]
pub struct HubPlate {
    /// The point in the world it hangs above.
    pub at: Vec3,
    pub title: String,
    pub detail: String,
    pub accent: Color,
    pub locked: bool,
    /// Doors stay marked at the edge of the screen while out of view.
    pub pin: bool,
}

#[derive(Resource, Default)]
pub struct HubPlates(pub Vec<HubPlate>);

#[derive(Component)]
struct HubVisual;

#[derive(Component)]
struct HubBob {
    base_y: f32,
    phase: f32,
    spin: f32,
}

#[derive(Component)]
struct HubLanternLight {
    phase: f32,
    repaired: bool,
}

/// The light and veil of a door, by where it stands, so they can flare as it is entered.
#[derive(Component)]
struct DoorFlare(Vec2);

#[derive(Resource, Default)]
struct HubState {
    built_layout: Option<u32>,
    built_profile_rev: u64,
    built_seals: SealSet,
    saved_run: Option<RunSave>,
    saved_profile_id: String,
    grace: f32,
}

fn diamond_mesh(radius: f32, height: f32) -> Mesh {
    let mut faces = Faces::default();
    let top = Vec3::Y * height;
    let bot = Vec3::NEG_Y * height;
    let ring = [
        Vec3::new(radius, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -radius),
        Vec3::new(-radius, 0.0, 0.0),
        Vec3::new(0.0, 0.0, radius),
    ];
    for i in 0..4 {
        let a = ring[i];
        let b = ring[(i + 1) % 4];
        faces.face(&[a, b, top]);
        faces.face(&[b, a, bot]);
    }
    faces.mesh()
}

pub fn plugin(app: &mut App) {
    app.init_resource::<HubFocus>()
        .init_resource::<HubPlates>()
        .init_resource::<HubState>()
        .add_systems(
            Update,
            (
                sync_hub_visuals,
                update_hub_interactions,
                gate_flourish,
                animate_hub,
            )
                .chain(),
        );
}

fn has_repair(profile_store: &ProfileStore, key: &str) -> bool {
    profile_store.active().hub_repairs.contains(key)
}

fn sync_saved_run(state: &mut HubState, profiles: &ProfileStore, force: bool) {
    let active_id = &profiles.active().id;
    if force || state.saved_profile_id != *active_id {
        state.saved_profile_id = active_id.clone();
        state.saved_run = persistence::load_for_profile(active_id);
    }
}

fn is_open(door: &Door, profiles: &ProfileStore, state: &HubState) -> bool {
    match door.way {
        Way::Mode(mode) => achievements::gate_open(profiles.active(), mode),
        Way::Resume => state.saved_run.is_some(),
    }
}

/// What the Daily sets today: its challenges, then its shells in firing order.
fn todays_terms(catalog: &Catalog) -> String {
    let seed = today();
    let seals = daily_seals(seed);
    let challenges: Vec<&str> = ChallengeSeal::ALL
        .into_iter()
        .filter(|&s| seals.has(s))
        .map(ChallengeSeal::label)
        .collect();
    let shells: Vec<&str> = daily_shells(seed, catalog)
        .iter()
        .filter_map(|id| catalog.content.shells.iter().find(|s| s.id == *id))
        .map(|s| s.name.as_str())
        .collect();
    format!("{}\n{}", challenges.join(" · "), shells.join(" · "))
}

/// The names hung over the doors and stations, as the active profile stands.
fn plates(profiles: &ProfileStore, state: &HubState, catalog: &Catalog) -> Vec<HubPlate> {
    let profile = profiles.active();
    let mut out = Vec::new();
    for door in &DOORS {
        let saved = state.saved_run.as_ref();
        if door.way == Way::Resume && saved.is_none() {
            continue;
        }
        let locked = !is_open(door, profiles, state);
        let detail = match door.way {
            Way::Mode(mode) if locked => {
                achievements::requirement(Reward::Gate(mode)).hint(profile)
            }
            Way::Resume => {
                saved.map_or_else(String::new, |save| format!("Chamber {}", save.depth + 1))
            }
            Way::Mode(GameMode::Daily) => format!("{}\n{}", door.blurb, todays_terms(catalog)),
            Way::Mode(_) => door.blurb.to_owned(),
        };
        out.push(HubPlate {
            at: Vec3::new(door.pos.x, 4.5 * door.scale, door.pos.y),
            title: door.name.to_owned(),
            detail,
            accent: door.theme,
            locked,
            pin: true,
        });
    }
    let mut station = |at: Vec2, height: f32, title: &str, detail: String, locked: bool| {
        out.push(HubPlate {
            at: Vec3::new(at.x, height, at.y),
            title: title.to_owned(),
            detail,
            accent: Color::srgb(0.87, 0.73, 0.46),
            locked,
            pin: false,
        });
    };
    station(
        PROFILE_MIRROR_POS,
        3.2,
        "PROFILE",
        profile.nickname.clone(),
        false,
    );
    station(
        LEADERBOARD_POS,
        4.1,
        "LEADERBOARD",
        "Best scores, yours and everyone's".to_owned(),
        false,
    );
    station(
        SEALS_POS,
        2.4,
        "CHALLENGES",
        format!(
            "{} of {} unlocked",
            achievements::open_seals(profile).count(),
            ChallengeSeal::ALL.len()
        ),
        false,
    );
    station(
        GALLERY_POS,
        2.7,
        "ACHIEVEMENTS",
        format!(
            "{} of {}",
            ACHIEVEMENTS
                .iter()
                .filter(|a| profile.achievements.contains(a.id))
                .count(),
            ACHIEVEMENTS.len()
        ),
        false,
    );
    let hall_open = achievements::practice_open(profile);
    station(
        PRACTICE_DOOR_POS,
        // Clear of the lock on the shut gate.
        4.2,
        "PRACTICE HALL",
        if hall_open {
            "Try every shell".to_owned()
        } else {
            achievements::requirement(Reward::PracticeHall).hint(profile)
        },
        !hall_open,
    );
    out
}

#[allow(clippy::too_many_arguments)]
fn sync_hub_visuals(
    mut commands: Commands,
    mut session: ResMut<Session>,
    content: Res<GameContent>,
    profiles: Res<ProfileStore>,
    style: Res<Style>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    mut fx_mats: ResMut<Assets<FxMat>>,
    existing: Query<Entity, With<HubVisual>>,
    mut mirrors: Query<&mut MirrorStand>,
    mut state: ResMut<HubState>,
    mut names: ResMut<HubPlates>,
) {
    if !session.in_hub() {
        if state.built_layout.is_some() {
            for entity in &existing {
                commands.entity(entity).despawn();
            }
            state.built_layout = None;
            state.saved_run = None;
            state.grace = 0.0;
            names.0.clear();
        }
        return;
    }

    let layout_changed = state.built_layout != Some(session.layout);
    let profile_changed = state.built_profile_rev != profiles.revision;
    if layout_changed || profile_changed {
        // Another profile may not have earned the seals or the hall that this one has.
        let open = if session.staged_seals {
            SealSet::ALL
        } else {
            achievements::open_seals(profiles.active())
        };
        let selected = session.run.selected_seals.unlocked(open);
        if session.run.selected_seals != selected {
            session.run.selected_seals = selected;
        }
        session.set_practice_open(achievements::practice_open(profiles.active()));
    }
    let seals_changed = state.built_seals != session.run.selected_seals;
    let cloak_rgb = profiles.active().cloak_color;
    let cloak_col = Color::srgb_u8(cloak_rgb[0], cloak_rgb[1], cloak_rgb[2]);
    if !layout_changed && !profile_changed && !seals_changed {
        // A wardrobe edit must not restart gate effects or recreate lights.
        for mut mirror in &mut mirrors {
            if mirror.color != cloak_col {
                mirror.color = cloak_col;
                if let Some(mut enamel) = surfaces.get_mut(&mirror.enamel) {
                    enamel.base_color = cloak_col;
                }
                if let Some(mut glass) = editions.get_mut(&mirror.glass) {
                    glass.base.base_color = cloak_col;
                    glass.base.emissive = LinearRgba::from(cloak_col) * 0.55;
                }
            }
        }
        return;
    }
    if layout_changed || seals_changed {
        session.sync_hub_seals(&content.0);
    }
    sync_saved_run(&mut state, &profiles, layout_changed || profile_changed);
    state.built_layout = Some(session.layout);
    state.built_profile_rev = profiles.revision;
    state.built_seals = session.run.selected_seals;
    if layout_changed {
        state.grace = 0.5;
    }
    names.0 = plates(&profiles, &state, &content.0);

    for entity in &existing {
        commands.entity(entity).despawn();
    }

    let root = commands
        .spawn((HubVisual, Transform::default(), Visibility::default()))
        .id();

    let lanterns_on = has_repair(&profiles, "lanterns");
    let flagstones_on = has_repair(&profiles, "flagstones");
    let fountain_on = has_repair(&profiles, "fountain");
    let seals_on = !achievements::open_seals(profiles.active()).is_empty();
    let earned = profiles.active().achievements.len();
    let trophy_count = RELIC_GOALS.iter().filter(|&&goal| earned >= goal).count();

    // The doors. Resume only stands while there is a run to go back to.
    for (i, door) in DOORS.iter().enumerate() {
        if door.way == Way::Resume && state.saved_run.is_none() {
            continue;
        }
        spawn_gate(
            &mut commands,
            root,
            door,
            is_open(door, &profiles, &state),
            &style,
            &mut meshes,
            &mut surfaces,
            &mut editions,
            &mut fx_mats,
            i as f32 * 1.2,
        );
    }
    spawn_braziers(
        &mut commands,
        root,
        seals_on,
        session.run.selected_seals,
        &style,
        &mut meshes,
        &mut surfaces,
    );

    // West: Leaderboard Podium + Achievement Gallery.
    spawn_podium(&mut commands, root, &style, &mut meshes);
    spawn_trophies(
        &mut commands,
        root,
        trophy_count,
        &style,
        &mut meshes,
        &mut surfaces,
        &mut editions,
    );
    spawn_stands(
        &mut commands,
        root,
        &session,
        &content,
        &style,
        &mut meshes,
        &mut editions,
    );

    if !achievements::practice_open(profiles.active()) {
        spawn_hall_gate(&mut commands, root, &style, &mut meshes, &mut surfaces);
    }

    // South: Profile Mirror Shrine tinted with the active profile's cloak accent.
    spawn_profile_mirror(
        &mut commands,
        root,
        cloak_col,
        &style,
        &mut meshes,
        &mut surfaces,
        &mut editions,
    );

    // South-West: Practice Post floor ring decal beneath the respawnable dummy.
    let ring_mat = surfaces.add(StandardMaterial {
        base_color: Color::srgba(0.65, 0.82, 0.86, 0.36),
        emissive: LinearRgba::from(Color::srgb(0.28, 0.72, 0.78)) * 0.6,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.entity(root).with_child((
        Mesh3d(
            meshes.add(
                Torus::new(1.25, 1.38)
                    .mesh()
                    .major_resolution(18)
                    .minor_resolution(4)
                    .build(),
            ),
        ),
        MeshMaterial3d(ring_mat),
        Transform::from_xyz(PRACTICE_POST_POS.x, 0.04, PRACTICE_POST_POS.y),
        NotShadowCaster,
    ));

    // Weathered -> repaired outer courtyard lanterns.
    spawn_lanterns(
        &mut commands,
        root,
        lanterns_on,
        &style,
        &mut meshes,
        &mut surfaces,
    );

    // Weathered -> repaired flanking courtyard fountains/basins.
    spawn_fountains(
        &mut commands,
        root,
        fountain_on,
        &style,
        &mut meshes,
        &mut surfaces,
        &mut fx_mats,
    );

    spawn_compass(&mut commands, root, &style, &mut meshes, flagstones_on);
}

fn mount_model(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, model: Model) {
    for (paint, mesh) in model.0 {
        commands.entity(parent).with_child((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(paint),
            Transform::default(),
        ));
    }
}

// Split each compass point down its spine like two differently cut stones.
// The longer north point runs out onto the main approach.
fn spawn_compass(
    commands: &mut Commands,
    root: Entity,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    repaired: bool,
) {
    let mut dial = Model::default();
    let edge = if repaired { &style.gold } else { &style.brass };
    for i in 0..16 {
        let angle = i as f32 * PI / 8.0;
        let at = Transform::from_xyz(0., 0.029, 0.).with_rotation(Quat::from_rotation_y(angle));
        dial.put(
            if i % 2 == 0 {
                &style.paving_dark
            } else {
                &style.paving_alt
            },
            arc(3, 0.181, 4.35, 5.08, 0.014),
            at,
        );
        dial.put(edge, arc(1, 0.027, 4.52, 4.93, 0.022), at);
        if i % 2 != 0 {
            continue;
        }
        let length = match i {
            0 => 6.35,
            4 | 8 | 12 => 4.18,
            _ => 3.08,
        };
        let tip = Vec3::new(0., 0.05, -length);
        let heel = Vec3::new(0., 0.05, -0.75);
        for side in [-1., 1.] {
            let mut half = Faces::default();
            let wing = Vec3::new(side * 0.54, 0.05, -1.65);
            half.face(&if side < 0. {
                [heel, tip, wing]
            } else {
                [heel, wing, tip]
            });
            dial.put(
                if side < 0. {
                    &style.paving_dark
                } else if i == 0 {
                    edge
                } else {
                    &style.pale
                },
                half.mesh(),
                at,
            );
        }
    }
    dial.stack(&style.paving_dark, 16, &[(0., 0.96), (0.095, 0.96)]);
    dial.add(edge, arc(16, PI, 0.65, 0.79, 0.018), Vec3::Y * 0.1);
    dial.stack(&style.pale, 4, &[(0.096, 0.43), (0.114, 0.43)]);
    mount_model(commands, root, meshes, dial);
}

#[allow(clippy::too_many_arguments)]
fn spawn_gate(
    commands: &mut Commands,
    parent: Entity,
    door: &Door,
    lit: bool,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
    editions: &mut Assets<EditionMat>,
    fx_mats: &mut Assets<FxMat>,
    phase: f32,
) {
    let (theme, accent) = (door.theme, door.accent);
    let gate = commands
        .spawn((
            ChildOf(parent),
            Transform::from_xyz(door.pos.x, 0.0, door.pos.y)
                .with_rotation(Quat::from_rotation_y(door.yaw))
                .with_scale(Vec3::splat(door.scale)),
            Visibility::default(),
        ))
        .id();
    let frame = commands
        .spawn((
            ChildOf(gate),
            Transform::default().with_scale(Vec3::new(1., COURT_HEIGHT, 1.)),
            Visibility::default(),
        ))
        .id();
    let mut masonry = stone_arch(style, !lit);
    let mut steps = Model::default();
    // A fan of paving extends out of the doorway on the entering side only.
    for i in -3i32..=3 {
        let turn = PI + i as f32 * PI / 7.;
        steps.put(
            if i % 2 == 0 {
                &style.paving_dark
            } else {
                &style.slate
            },
            arc(2, PI / 14. - 0.009, 0.12, 2.55, 0.08),
            Transform::from_xyz(0., 0.045, 0.).with_rotation(Quat::from_rotation_y(turn)),
        );
    }
    if lit {
        let line = surfaces.add(StandardMaterial {
            base_color: theme,
            emissive: LinearRgba::from(theme) * 1.5,
            unlit: true,
            ..default()
        });
        masonry.add(&line, arch_trim(), Vec3::new(0., SPRING, 0.54));
        for x in [-1.43, 1.43] {
            steps.add(
                &line,
                Cuboid::new(0.09, 0.02, 1.52).into(),
                Vec3::new(x, 0.095, 0.88),
            );
        }
        for z in [1.32, 1.94] {
            for sign in [-1., 1.] {
                steps.put(
                    &line,
                    Cuboid::new(0.89, 0.024, 0.14).into(),
                    Transform::from_xyz(sign * 0.38, 0.098, z)
                        .with_rotation(Quat::from_rotation_y(-sign * 0.5)),
                );
            }
        }
        let veil = fx_mats.add(make_fx_mat(
            theme,
            accent,
            1.15,
            FxMode::PortalVeil,
            0.0,
            phase,
            1.1,
        ));
        commands.entity(gate).with_child((
            DoorFlare(door.pos),
            Mesh3d(meshes.add(Rectangle::new(3.18, 2. * SPRING * COURT_HEIGHT))),
            MeshMaterial3d(veil),
            Transform::from_xyz(0.0, SPRING * COURT_HEIGHT, 0.04),
            NotShadowCaster,
        ));
        let orb_mat = editions.add(make_edition_mat(
            theme,
            LinearRgba::from(theme) * 1.5,
            0.18,
            0.65,
            EditionKind::Foil,
            1.35,
            phase * 0.25,
        ));
        commands.entity(gate).with_child((
            HubBob {
                base_y: 4.38,
                phase,
                spin: 1.4,
            },
            Mesh3d(meshes.add(diamond_mesh(0.32, 0.44))),
            MeshMaterial3d(orb_mat),
            Transform::from_xyz(0.0, 4.38, 0.0),
        ));
        commands.entity(gate).with_child((
            DoorFlare(door.pos),
            PointLight {
                color: theme,
                intensity: 145_000.0,
                range: 14.0,
                radius: 0.45,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, 1.6, 1.2),
        ));
    } else {
        // A closed grille and the same diamond cut as the floating open gem.
        for i in -3i32..=3 {
            let x = i as f32 * 0.43;
            let h = 1.1 + SPRING * (1. - (x / 1.56).powi(2)).sqrt();
            masonry.add(
                &style.ink,
                Cuboid::new(0.14, h, 0.17).into(),
                Vec3::new(x, h * 0.5, 0.),
            );
        }
        masonry.add(
            &style.slate,
            Cuboid::new(3.24, 0.22, 0.22).into(),
            Vec3::new(0., 0.88, 0.),
        );
        masonry.add(
            &style.wall_top,
            diamond_mesh(0.42, 0.5),
            Vec3::new(0., 0.88, 0.16),
        );
    }
    mount_model(commands, frame, meshes, masonry);
    mount_model(commands, gate, meshes, steps);
}

fn spawn_braziers(
    commands: &mut Commands,
    parent: Entity,
    lit: bool,
    seals: SealSet,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
) {
    let bowl = meshes.add(Cylinder::new(0.46, 0.28));
    let stand = meshes.add(Cylinder::new(0.24, 0.72));
    let flame = meshes.add(diamond_mesh(0.22, 0.34));
    let active_count = seals.count() as usize;
    let amber_flame = surfaces.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.66, 0.24),
        emissive: LinearRgba::from(Color::srgb(1.0, 0.56, 0.16)) * 2.4,
        unlit: true,
        ..default()
    });
    let seal_flame = surfaces.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.96, 0.88),
        emissive: LinearRgba::from(Color::srgb(0.24, 0.92, 0.86)) * 3.0,
        unlit: true,
        ..default()
    });
    for (i, &pos) in BRAZIER_POSITIONS.iter().enumerate() {
        let empowered = lit && i < active_count;
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(pos.x, 0.0, pos.y),
                Visibility::default(),
            ))
            .id();
        commands.entity(root).with_child((
            Mesh3d(stand.clone()),
            MeshMaterial3d(style.slate.clone()),
            Transform::from_xyz(0.0, 0.36, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(bowl.clone()),
            MeshMaterial3d(if lit {
                style.brass.clone()
            } else {
                style.ink.clone()
            }),
            Transform::from_xyz(0.0, 0.82, 0.0),
        ));
        if lit {
            commands.entity(root).with_child((
                HubBob {
                    base_y: 1.18,
                    phase: i as f32 * 1.4,
                    spin: if empowered { 3.1 } else { 2.1 },
                },
                Mesh3d(flame.clone()),
                MeshMaterial3d(if empowered {
                    seal_flame.clone()
                } else {
                    amber_flame.clone()
                }),
                Transform::from_xyz(0.0, 1.18, 0.0),
                NotShadowCaster,
            ));
            commands.entity(root).with_child((
                PointLight {
                    color: if empowered {
                        Color::srgb(0.28, 0.94, 0.88)
                    } else {
                        Color::srgb(1.0, 0.68, 0.28)
                    },
                    intensity: if empowered { 72_000.0 } else { 48_000.0 },
                    range: 9.0,
                    radius: 0.25,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_xyz(0.0, 1.35, 0.0),
            ));
        }
    }
}

fn spawn_podium(commands: &mut Commands, parent: Entity, style: &Style, meshes: &mut Assets<Mesh>) {
    let root = commands
        .spawn((
            ChildOf(parent),
            Transform::from_xyz(LEADERBOARD_POS.x, 0., LEADERBOARD_POS.y),
            Visibility::default(),
        ))
        .id();
    let mut podium = Model::default();
    podium.stack(&style.slate, 12, &[(0., 2.12), (0.14, 2.12), (0.26, 1.98)]);
    // Second, first, third. The rank pips sit on the front of each drum.
    for (x, height, rank) in [(-1.26, 1.12, 2), (0., 1.62, 1), (1.26, 0.82, 3)] {
        let foot = Vec3::new(x, 0., if rank == 1 { 0. } else { 0.25 });
        podium.add(
            &style.wall,
            profile(8, &[(0.26, 0.64), (0.4, 0.58), (height, 0.54)]),
            foot,
        );
        podium.add(
            if rank == 1 {
                &style.brass
            } else {
                &style.wall_top
            },
            profile(
                8,
                &[(height, 0.64), (height + 0.12, 0.64), (height + 0.18, 0.54)],
            ),
            foot,
        );
        for i in 0..rank {
            let dx = (i as f32 - (rank - 1) as f32 * 0.5) * 0.22;
            podium.add(
                &style.pale,
                diamond_mesh(0.1, 0.15),
                foot + Vec3::new(dx, height - 0.25, 0.52),
            );
        }
    }
    // A wide, hollow winner's cup with two loop handles.
    podium.stack(
        &style.brass,
        10,
        &[
            (1.8, 0.46),
            (1.94, 0.34),
            (2., 0.15),
            (2.32, 0.15),
            (2.54, 0.58),
            (3.04, 0.78),
            (3.12, 0.78),
            (3.12, 0.63),
            (2.68, 0.45),
        ],
    );
    for side in [-1., 1.] {
        podium.put(
            &style.brass,
            arc(10, PI, 0.27, 0.38, 0.14),
            Transform::from_xyz(side * 0.74, 2.78, 0.)
                .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        );
    }
    podium.add(&style.recall, diamond_mesh(0.29, 0.43), Vec3::Y * 3.22);
    mount_model(commands, root, meshes, podium);
}

fn spawn_trophies(
    commands: &mut Commands,
    parent: Entity,
    unlocked: usize,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
    editions: &mut Assets<EditionMat>,
) {
    let plinth = meshes.add(Cuboid::new(1.0, 0.95, 1.0));
    let cap = meshes.add(Cuboid::new(1.18, 0.16, 1.18));
    let relic = meshes.add(diamond_mesh(0.28, 0.42));
    let colors = [
        Color::srgb(0.28, 0.92, 0.78),
        Color::srgb(0.95, 0.78, 0.32),
        Color::srgb(0.76, 0.56, 1.0),
    ];
    for (i, &pos) in TROPHY_POSITIONS.iter().enumerate() {
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(pos.x, 0.0, pos.y),
                Visibility::default(),
            ))
            .id();
        commands.entity(root).with_child((
            Mesh3d(plinth.clone()),
            MeshMaterial3d(style.wall.clone()),
            Transform::from_xyz(0.0, 0.475, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(cap.clone()),
            MeshMaterial3d(style.wall_top.clone()),
            Transform::from_xyz(0.0, 1.02, 0.0),
        ));
        if i < unlocked {
            let mat = editions.add(make_edition_mat(
                colors[i],
                LinearRgba::from(colors[i]) * 1.4,
                0.20,
                0.92,
                EditionKind::Foil,
                1.2,
                i as f32 * 0.4,
            ));
            commands.entity(root).with_child((
                HubBob {
                    base_y: 1.65,
                    phase: i as f32 * 1.5,
                    spin: 1.35,
                },
                Mesh3d(relic.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(0.0, 1.65, 0.0),
            ));
        } else {
            let dust = surfaces.add(StandardMaterial {
                base_color: Color::srgb(0.34, 0.36, 0.42),
                perceptual_roughness: 0.95,
                ..default()
            });
            commands.entity(root).with_child((
                Mesh3d(meshes.add(Cuboid::new(0.45, 0.14, 0.45))),
                MeshMaterial3d(dust),
                Transform::from_xyz(0.0, 1.15, 0.0).with_rotation(Quat::from_rotation_y(0.45)),
            ));
        }
    }
}

/// What shows that the Practice Hall is shut. The camera looks straight down the line of the
/// grate that does the blocking, so this lays a lattice and a lock flat where they can be seen.
fn spawn_hall_gate(
    commands: &mut Commands,
    parent: Entity,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
) {
    // The doorway is this long, and the lattice sits just above the grate's own top rail.
    const SPAN: f32 = 7.0;
    const DECK: f32 = 1.28;
    const SLATS: i32 = 9;
    let gate = commands
        .spawn((
            ChildOf(parent),
            Transform::from_xyz(PRACTICE_DOOR_POS.x, 0.0, PRACTICE_DOOR_POS.y),
            Visibility::default(),
        ))
        .id();
    let mut part = |mesh: Handle<Mesh>, material: &Handle<Surface>, at: Vec3| {
        commands.entity(gate).with_child((
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            Transform::from_translation(at),
        ));
    };
    let rail = meshes.add(Cuboid::new(0.14, 0.12, SPAN));
    let slat = meshes.add(Cuboid::new(0.86, 0.12, 0.2));
    let leg = meshes.add(Cuboid::new(0.12, DECK, 0.12));
    for x in [-0.34_f32, 0.34] {
        part(rail.clone(), &style.brass, Vec3::new(x, DECK, 0.0));
    }
    for i in 0..SLATS {
        let z = (i as f32 / (SLATS - 1) as f32 - 0.5) * (SPAN - 0.4);
        part(slat.clone(), &style.brass, Vec3::new(0.0, DECK + 0.02, z));
        for x in [-0.34_f32, 0.34] {
            part(leg.clone(), &style.slate, Vec3::new(x, DECK * 0.5, z));
        }
    }

    // The lock: a brass boss with a dark face and a keyhole in it.
    part(
        meshes.add(Cylinder::new(0.82, 0.16)),
        &style.brass,
        Vec3::new(0.0, DECK + 0.14, 0.0),
    );
    part(
        meshes.add(Cylinder::new(0.64, 0.06)),
        &style.slate,
        Vec3::new(0.0, DECK + 0.22, 0.0),
    );
    part(
        meshes.add(Cylinder::new(0.2, 0.04)),
        &style.brass,
        Vec3::new(0.0, DECK + 0.26, -0.12),
    );
    part(
        meshes.add(Cuboid::new(0.14, 0.04, 0.42)),
        &style.brass,
        Vec3::new(0.0, DECK + 0.26, 0.14),
    );

    let warning = surfaces.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.62, 0.22, 0.34),
        emissive: LinearRgba::from(Color::srgb(0.95, 0.56, 0.18)) * 0.7,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.entity(gate).with_child((
        Mesh3d(meshes.add(Cuboid::new(2.0, 0.02, SPAN))),
        MeshMaterial3d(warning),
        Transform::from_xyz(0.0, 0.035, 0.0),
        NotShadowCaster,
    ));
}

/// A plinth and a floating shell for every stand in the practice hall.
fn spawn_stands(
    commands: &mut Commands,
    parent: Entity,
    session: &Session,
    content: &GameContent,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    editions: &mut Assets<EditionMat>,
) {
    let mut stands = Model::default();
    for (i, (id, at)) in session.shell_stands().iter().enumerate() {
        let behavior = content
            .0
            .shell_def(id)
            .map_or("", |d| d.behavior_id.as_str());
        let colour = reward_color(content, id, style.shell_color);
        let (core, rim) = crate::shells::model(behavior, 0.4);
        let glass = editions.add(make_edition_mat(
            colour,
            LinearRgba::from(colour) * 0.85,
            0.16,
            0.55,
            crate::shells::edition_for_behavior(behavior).0,
            crate::shells::edition_for_behavior(behavior).1,
            i as f32 * 0.28,
        ));
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(at.x, 0.0, at.y),
                Visibility::default(),
            ))
            .id();
        let foot = Vec3::new(at.x, 0., at.y);
        stands.add(
            &style.slate,
            profile(8, &[(0., 0.93), (0.14, 0.93), (0.21, 0.78)]),
            foot,
        );
        stands.add(
            &style.wall_top,
            profile(8, &[(0.21, 0.7), (0.38, 0.44), (0.56, 0.68)]),
            foot,
        );
        stands.add(
            &style.brass,
            arc(8, PI, 0.5, 0.71, 0.1),
            foot + Vec3::Y * 0.59,
        );
        let shell = commands
            .spawn((
                ChildOf(root),
                HubBob {
                    base_y: 1.25,
                    phase: i as f32,
                    spin: 1.2,
                },
                Mesh3d(meshes.add(core)),
                MeshMaterial3d(glass),
                Transform::from_xyz(0.0, 1.25, 0.0),
            ))
            .id();
        commands
            .entity(shell)
            .with_child((Mesh3d(meshes.add(rim)), MeshMaterial3d(style.brass.clone())));
    }
    mount_model(commands, parent, meshes, stands);
}

#[derive(Component)]
struct MirrorStand {
    color: Color,
    enamel: Handle<Surface>,
    glass: Handle<EditionMat>,
}

fn spawn_profile_mirror(
    commands: &mut Commands,
    parent: Entity,
    cloak_color: Color,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
    editions: &mut Assets<EditionMat>,
) {
    let root = commands
        .spawn((
            ChildOf(parent),
            Transform::from_xyz(PROFILE_MIRROR_POS.x, 0.0, PROFILE_MIRROR_POS.y),
            Visibility::default(),
        ))
        .id();
    // Tip the looking glass towards the high camera. Local Y is the face normal.
    let mut stand = Model::default();
    let turn = Quat::from_rotation_x(0.78);
    let pivot = Vec3::Y * 1.64;
    let face = Transform::from_translation(pivot).with_rotation(turn);
    stand.stack(&style.slate, 12, &[(0., 1.95), (0.14, 1.95), (0.26, 1.76)]);
    stand.stack(&style.wall_top, 12, &[(0.26, 1.68), (0.34, 1.58)]);
    stand.put(
        &style.wall,
        profile(16, &[(-0.26, 1.25), (-0.08, 1.51), (0., 1.51)]),
        face,
    );
    stand.put(&style.brass, arc(16, PI, 1.21, 1.38, 0.18), face);
    let enamel = surfaces.add(StandardMaterial {
        base_color: cloak_color,
        perceptual_roughness: 1.,
        ..default()
    });
    for side in [-1., 1.] {
        let foot = Vec3::X * (1.51 * side);
        stand.add(
            &style.wall,
            profile(8, &[(0.16, 0.38), (0.46, 0.32), (1.6, 0.19), (1.76, 0.25)]),
            foot,
        );
        stand.add(
            &style.brass,
            profile(8, &[(1.76, 0.26), (1.86, 0.26)]),
            foot,
        );
        stand.add(&enamel, diamond_mesh(0.23, 0.34), foot + Vec3::Y * 2.18);
    }
    for i in 0..8 {
        let a = i as f32 * PI / 4.;
        let pos = pivot + turn * Vec3::new(1.43 * a.sin(), 0.05, 1.43 * a.cos());
        stand.put(
            &enamel,
            diamond_mesh(0.16, 0.15),
            Transform::from_translation(pos).with_rotation(turn),
        );
    }
    mount_model(commands, root, meshes, stand);
    let glass = editions.add(make_edition_mat(
        cloak_color,
        LinearRgba::from(cloak_color) * 0.55,
        0.16,
        0.0,
        EditionKind::Holographic,
        1.1,
        0.2,
    ));
    commands.entity(root).insert(MirrorStand {
        color: cloak_color,
        enamel,
        glass: glass.clone(),
    });
    commands.entity(root).with_child((
        Mesh3d(meshes.add(profile(16, &[(0., 1.22), (0.045, 1.22)]))),
        MeshMaterial3d(glass),
        face,
        NotShadowCaster,
    ));
}

fn spawn_lanterns(
    commands: &mut Commands,
    parent: Entity,
    repaired: bool,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
) {
    let mut lamps = Model::default();
    let glass = surfaces.add(StandardMaterial {
        base_color: if repaired {
            Color::srgb(1.0, 0.76, 0.34)
        } else {
            Color::srgb(0.28, 0.30, 0.36)
        },
        emissive: if repaired {
            LinearRgba::from(Color::srgb(1.0, 0.62, 0.22)) * 2.2
        } else {
            LinearRgba::BLACK
        },
        unlit: repaired,
        ..default()
    });
    for (i, &pos) in LANTERN_POSITIONS.iter().enumerate() {
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(pos.x, 0.0, pos.y),
                Visibility::default(),
            ))
            .id();
        let foot = Vec3::new(pos.x, 0., pos.y);
        lamps.add(
            &style.wall,
            profile(
                8,
                &[
                    (0., 0.62),
                    (0.22, 0.62),
                    (0.38, 0.39),
                    (1.36, 0.24),
                    (1.52, 0.46),
                ],
            ),
            foot,
        );
        lamps.add(
            &style.brass,
            profile(8, &[(1.52, 0.46), (1.61, 0.46)]),
            foot,
        );
        lamps.add(
            &glass,
            profile(8, &[(1.61, 0.23), (1.96, 0.36), (2.28, 0.23)]),
            foot,
        );
        lamps.add(
            &style.wall_top,
            profile(8, &[(2.28, 0.5), (2.37, 0.5), (2.64, 0.12), (2.74, 0.)]),
            foot,
        );
        commands.entity(root).with_child((
            HubLanternLight {
                phase: i as f32 * 1.1,
                repaired,
            },
            PointLight {
                color: Color::srgb(1.0, 0.72, 0.34),
                intensity: 0.0,
                range: 12.0,
                radius: 0.3,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(0.0, 1.96, 0.0),
        ));
    }
    mount_model(commands, parent, meshes, lamps);
}

fn spawn_fountains(
    commands: &mut Commands,
    parent: Entity,
    repaired: bool,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
    fx_mats: &mut Assets<FxMat>,
) {
    let mut basins = Model::default();
    let water = meshes.add(Circle::new(1.52));
    for (i, &pos) in FOUNTAIN_POSITIONS.iter().enumerate() {
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(pos.x, 0.0, pos.y),
                Visibility::default(),
            ))
            .id();
        let foot = Vec3::new(pos.x, 0., pos.y);
        basins.add(
            &style.slate,
            profile(12, &[(0., 2.08), (0.12, 2.08), (0.19, 1.9)]),
            foot,
        );
        basins.add(
            &style.wall,
            arc(12, PI, 1.42, 1.83, 0.32),
            foot + Vec3::Y * 0.34,
        );
        for j in 0..12 {
            let paint = if repaired && j % 3 == 0 {
                &style.brass
            } else {
                &style.wall_top
            };
            basins.put(
                paint,
                arc(1, 0.25, 1.46, 1.93, 0.14),
                Transform::from_translation(foot + Vec3::Y * 0.56)
                    .with_rotation(Quat::from_rotation_y((j as f32 + 0.5) * PI / 6.)),
            );
        }
        basins.add(
            &style.wall_top,
            profile(
                8,
                &[
                    (0.19, 0.56),
                    (0.52, 0.38),
                    (0.96, 0.2),
                    (1.18, 0.68),
                    (1.26, 0.68),
                ],
            ),
            foot,
        );
        basins.add(
            if repaired { &style.brass } else { &style.slate },
            diamond_mesh(0.26, 0.42),
            foot + Vec3::Y * 1.64,
        );
        if repaired {
            let water_mat = fx_mats.add(make_fx_mat(
                Color::srgb(0.22, 0.78, 0.80),
                Color::srgb(0.74, 1.0, 0.96),
                0.85,
                FxMode::ThermalSpiral,
                0.0,
                i as f32 * 1.6,
                0.9,
            ));
            commands.entity(root).with_child((
                Mesh3d(water.clone()),
                MeshMaterial3d(water_mat),
                Transform::from_xyz(0.0, 0.43, 0.0)
                    .with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
                NotShadowCaster,
            ));
        } else {
            let dry = surfaces.add(StandardMaterial {
                base_color: Color::srgb(0.32, 0.34, 0.38),
                perceptual_roughness: 0.98,
                ..default()
            });
            commands.entity(root).with_child((
                Mesh3d(water.clone()),
                MeshMaterial3d(dry),
                Transform::from_xyz(0.0, 0.21, 0.0)
                    .with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
                NotShadowCaster,
            ));
        }
    }
    mount_model(commands, parent, meshes, basins);
}

fn animate_hub(
    mirror: crate::ui::Mirror,
    mut stands: Query<&mut Visibility, With<MirrorStand>>,
    time: Res<Time>,
    day_cycle: Res<DayCycle>,
    session: Res<Session>,
    mut bobs: Query<(&HubBob, &mut Transform)>,
    mut lights: Query<(&HubLanternLight, &mut PointLight), Without<DoorFlare>>,
    mut door_lights: Query<(&DoorFlare, &mut PointLight)>,
    veils: Query<(&DoorFlare, &MeshMaterial3d<FxMat>)>,
    mut fx_mats: ResMut<Assets<FxMat>>,
) {
    for mut stand in &mut stands {
        stand.set_if_neq(if mirror.open(&session) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    let t = time.elapsed_secs();
    for (bob, mut at) in &mut bobs {
        at.translation.y = bob.base_y + (t * 2.2 + bob.phase).sin() * 0.14;
        at.rotation = Quat::from_rotation_y(t * bob.spin + bob.phase);
    }
    let lamp = day_cycle.lantern_factor(0.1);
    for (light_info, mut light) in &mut lights {
        let wanted = if !light_info.repaired || lamp <= 0.001 {
            0.0
        } else {
            let flicker = 0.92 + 0.08 * (t * 3.6 + light_info.phase).sin();
            78_000.0 * lamp * flicker
        };
        if (light.intensity - wanted).abs() > 25.0 || (wanted == 0.0 && light.intensity != 0.0) {
            light.intensity = wanted;
        }
    }

    // The door being walked into swells.
    let TransitionPhase::GateIn { timer } = session.run.transition else {
        return;
    };
    let Some(mouth) = session.gate.as_ref().map(|g| g.mouth) else {
        return;
    };
    let swell = (timer / GATE_IN_SECS).clamp(0.0, 1.0);
    for (flare, mut light) in &mut door_lights {
        if flare.0 == mouth {
            light.intensity = 145_000.0 * (1.0 + 5.0 * swell);
        }
    }
    for (flare, material) in &veils {
        if flare.0 == mouth
            && let Some(mut veil) = fx_mats.get_mut(&material.0)
        {
            veil.data.color.w = 1.15 + 1.6 * swell;
            veil.data.params.w = 1.1 + 3.0 * swell;
        }
    }
}

/// Sparks and a jolt as a door takes hold, and again as the skater goes through.
fn gate_flourish(
    session: Res<Session>,
    mut particles: ResMut<ParticleStore>,
    mut shake: ResMut<Shake>,
    mut stage: Local<u8>,
) {
    let TransitionPhase::GateIn { timer } = session.run.transition else {
        *stage = 0;
        return;
    };
    let Some(mouth) = session.gate.as_ref().map(|g| g.mouth) else {
        return;
    };
    let now = if timer < GATE_SLIDE_SECS { 1 } else { 2 };
    if *stage >= now {
        return;
    }
    *stage = now;
    let colour = DOORS
        .iter()
        .find(|d| d.pos == mouth)
        .map_or(LinearRgba::WHITE, |d| LinearRgba::from(d.theme));
    let reach = if now == 1 { 2.6 } else { 4.4 };
    particles.ring(mouth, 0.3, reach, 0.55, colour, true);
    particles.sparks(mouth, 10 * usize::from(now), 4.0 + f32::from(now), colour);
    shake.add(0.12 * f32::from(now));
}

#[allow(clippy::too_many_arguments)]
fn update_hub_interactions(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    paused: Res<Paused>,
    loadout: Res<LoadoutOpen>,
    profiles: Res<ProfileStore>,
    mut commands: Commands,
    mut session: ResMut<Session>,
    mut focus: ResMut<HubFocus>,
    mut panel: ResMut<Panel>,
    mut state: ResMut<HubState>,
    mut was_covered: Local<bool>,
) {
    if !session.in_hub()
        || session.run.phase != RunPhase::Playing
        || matches!(session.run.transition, TransitionPhase::GateIn { .. })
    {
        focus.set_if_neq(HubFocus::None);
        return;
    }
    if paused.0 || loadout.0 || *panel != Panel::None {
        *was_covered = true;
        return;
    }
    // The press that closed a menu does not open it again.
    let just_uncovered = std::mem::take(&mut *was_covered);

    sync_saved_run(&mut state, &profiles, false);
    if state.grace > 0.0 {
        state.grace = (state.grace - time.delta_secs()).max(0.0);
        focus.set_if_neq(HubFocus::None);
        return;
    }

    let pos = session.game.player.pos;
    for door in &DOORS {
        if !is_open(door, &profiles, &state) || !door.holds(pos) {
            continue;
        }
        let destination = match door.way {
            Way::Mode(mode) => Destination::Run(mode),
            Way::Resume => match &state.saved_run {
                Some(save) => Destination::Resume(Box::new(save.clone())),
                None => continue,
            },
        };
        session.enter_gate(GateEntry {
            destination,
            from: pos,
            mouth: door.pos,
            inward: -door.front(),
        });
        focus.set_if_neq(HubFocus::None);
        return;
    }

    // The nearest station in reach answers to the interact button.
    let braziers = BRAZIER_POSITIONS
        .iter()
        .map(|b| b.distance(pos))
        .fold(f32::MAX, f32::min);
    let next = [
        (
            HubFocus::ProfileMirror,
            pos.distance(PROFILE_MIRROR_POS),
            INTERACT_RADIUS,
        ),
        (
            HubFocus::Leaderboard,
            pos.distance(LEADERBOARD_POS),
            INTERACT_RADIUS,
        ),
        (HubFocus::Gallery, pos.distance(GALLERY_POS), 3.6),
        (HubFocus::SealsAltar, braziers, INTERACT_RADIUS * 0.85),
    ]
    .into_iter()
    .filter(|&(_, distance, reach)| distance <= reach)
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map_or(HubFocus::None, |(station, ..)| station);
    focus.set_if_neq(next);

    let interact = keys.just_pressed(KeyCode::KeyE)
        || keys.just_pressed(KeyCode::KeyF)
        || keys.just_pressed(KeyCode::Enter)
        || pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    if !interact || just_uncovered {
        return;
    }
    match next {
        HubFocus::None => {}
        HubFocus::ProfileMirror => commands.insert_resource(StagedMenu(MenuPage::Profile)),
        HubFocus::Leaderboard => *panel = Panel::Board,
        HubFocus::SealsAltar => *panel = Panel::Seals,
        HubFocus::Gallery => *panel = Panel::Achievements,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doorway_is_entered_from_the_front_and_nowhere_near_its_posts() {
        for door in &DOORS {
            let front = door.front();
            assert!(door.holds(door.pos), "{}", door.name);
            assert!(door.holds(door.pos + front * 0.4), "{}", door.name);
            assert!(!door.holds(door.pos + front * 2.0), "{}", door.name);
            let along = Vec2::new(front.y, -front.x);
            assert!(!door.holds(door.pos + along * 2.0), "{}", door.name);
            // The front of every door is turned towards the courtyard.
            assert!(front.dot(-door.pos) > 0.0, "{}", door.name);
        }
    }
}
