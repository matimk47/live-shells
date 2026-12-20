//! Diegetic Hub ("The Sanctum Courtyard"): the doors into each mode, challenge seal braziers,
//! achievement gallery, leaderboard monolith, profile mirror shrine, the practice hall, and
//! weathered -> repaired progression visuals driven by `ProfileData`.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use sim::modes::{ChallengeSeal, GameMode, SealSet};

use crate::GameContent;
use crate::achievements::{self, ACHIEVEMENTS, Reward};
use crate::archways::reward_color;
use crate::mesh::Faces;
use crate::persistence::{self, RunSave};
use crate::profiles::ProfileStore;
use crate::session::{
    Destination, GATE_IN_SECS, GATE_SLIDE_SECS, GateEntry, RunPhase, Session, TransitionPhase,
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
        name: "NORMAL RUN",
        blurb: "Endless · a Warden every 5 chambers",
        pos: Vec2::new(0.0, -14.2),
        yaw: 0.0,
        scale: 1.15,
        theme: Color::srgb(0.22, 0.90, 0.84),
        accent: Color::srgb(0.84, 1.0, 0.98),
    },
    Door {
        way: Way::Resume,
        name: "RESUME RUN",
        blurb: "Carry on where you left off",
        pos: Vec2::new(11.5, -12.0),
        yaw: -0.55,
        scale: 0.96,
        theme: Color::srgb(1.0, 0.68, 0.28),
        accent: Color::srgb(1.0, 0.94, 0.72),
    },
    Door {
        way: Way::Mode(GameMode::Ascent),
        name: "ASCENT",
        blurb: "20 chambers to a finale Warden",
        pos: Vec2::new(-11.5, -12.0),
        yaw: 0.55,
        scale: 0.96,
        theme: Color::srgb(0.95, 0.78, 0.34),
        accent: Color::srgb(1.0, 0.95, 0.76),
    },
    Door {
        way: Way::Mode(GameMode::Gauntlet),
        name: "WARDEN GAUNTLET",
        blurb: "6 Wardens back to back",
        pos: Vec2::new(17.8, -3.0),
        yaw: -FRAC_PI_2,
        scale: 0.84,
        theme: Color::srgb(0.95, 0.42, 0.42),
        accent: Color::srgb(1.0, 0.82, 0.66),
    },
    Door {
        way: Way::Mode(GameMode::Blitz),
        name: "BLITZ",
        blurb: "10 chambers on the clock",
        pos: Vec2::new(17.8, 3.0),
        yaw: -FRAC_PI_2,
        scale: 0.84,
        theme: Color::srgb(0.45, 0.76, 1.0),
        accent: Color::srgb(0.84, 0.96, 1.0),
    },
    Door {
        way: Way::Mode(GameMode::Daily),
        name: "DAILY",
        blurb: "Today's 10 chambers, the same for all",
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

/// The names hung over the doors and stations, as the active profile stands.
fn plates(profiles: &ProfileStore, state: &HubState) -> Vec<HubPlate> {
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
        "Your records and everyone's".to_owned(),
        false,
    );
    station(
        SEALS_POS,
        2.4,
        "CHALLENGE SEALS",
        format!(
            "{} of {} unsealed",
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
        let open = achievements::open_seals(profiles.active());
        let selected = SealSet(session.run.selected_seals.0 & open.0);
        if session.run.selected_seals != selected {
            session.run.selected_seals = selected;
        }
        session.set_practice_open(achievements::practice_open(profiles.active()));
    }
    let seals_changed = state.built_seals != session.run.selected_seals;
    if !layout_changed && !profile_changed && !seals_changed {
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
    names.0 = plates(&profiles, &state);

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

    // West: Leaderboard Monolith + Achievement Gallery.
    spawn_monolith(
        &mut commands,
        root,
        &style,
        &mut meshes,
        &mut surfaces,
        &mut editions,
    );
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
    let cloak_rgb = profiles.active().cloak_color;
    let cloak_col = Color::srgb_u8(cloak_rgb[0], cloak_rgb[1], cloak_rgb[2]);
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

    // Optional gleaming compass glow inlay once flagstones are repaired.
    if flagstones_on {
        let compass_mat = surfaces.add(StandardMaterial {
            base_color: Color::srgba(0.88, 0.74, 0.42, 0.52),
            emissive: LinearRgba::from(Color::srgb(0.95, 0.76, 0.38)) * 0.85,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.entity(root).with_child((
            Mesh3d(
                meshes.add(
                    Torus::new(4.86, 4.98)
                        .mesh()
                        .major_resolution(32)
                        .minor_resolution(4)
                        .build(),
                ),
            ),
            MeshMaterial3d(compass_mat),
            Transform::from_xyz(0.0, 0.035, 0.0),
            NotShadowCaster,
        ));
    }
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
    let post_h = if lit { 2.45 } else { 1.55 };
    let post_mesh = meshes.add(Cuboid::new(0.62, post_h, 0.74));
    let plinth_mesh = meshes.add(Cuboid::new(0.92, 0.24, 1.02));
    for sx in [-1.95_f32, 1.95] {
        commands.entity(gate).with_child((
            Mesh3d(post_mesh.clone()),
            MeshMaterial3d(if lit {
                style.wall.clone()
            } else {
                style.slate.clone()
            }),
            Transform::from_xyz(sx, post_h * 0.5, 0.0),
        ));
        commands.entity(gate).with_child((
            Mesh3d(plinth_mesh.clone()),
            MeshMaterial3d(style.wall_top.clone()),
            Transform::from_xyz(sx, 0.12, 0.0),
        ));
    }

    if lit {
        commands.entity(gate).with_child((
            Mesh3d(meshes.add(Cuboid::new(4.7, 0.34, 0.88))),
            MeshMaterial3d(style.wall_top.clone()),
            Transform::from_xyz(0.0, 2.58, 0.0),
        ));
        let strip_mat = surfaces.add(StandardMaterial {
            base_color: theme,
            emissive: LinearRgba::from(theme) * 2.2,
            unlit: true,
            ..default()
        });
        commands.entity(gate).with_child((
            Mesh3d(meshes.add(Cuboid::new(3.8, 0.10, 0.12))),
            MeshMaterial3d(strip_mat),
            Transform::from_xyz(0.0, 2.58, 0.46),
            NotShadowCaster,
        ));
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
            Mesh3d(meshes.add(Rectangle::new(3.26, 2.25))),
            MeshMaterial3d(veil),
            Transform::from_xyz(0.0, 1.15, 0.04),
            NotShadowCaster,
        ));
        let runner_mat = surfaces.add(StandardMaterial {
            base_color: theme.with_alpha(0.34),
            emissive: LinearRgba::from(theme) * 1.1,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.entity(gate).with_child((
            Mesh3d(meshes.add(Cuboid::new(3.2, 0.04, 2.4))),
            MeshMaterial3d(runner_mat),
            Transform::from_xyz(0.0, 0.025, 1.35),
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
                base_y: 3.35,
                phase,
                spin: 1.4,
            },
            Mesh3d(meshes.add(diamond_mesh(0.32, 0.44))),
            MeshMaterial3d(orb_mat),
            Transform::from_xyz(0.0, 3.35, 0.0),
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
        // Weathered broken lintel slab lying low at the base.
        commands.entity(gate).with_child((
            Mesh3d(meshes.add(Cuboid::new(2.2, 0.28, 0.65))),
            MeshMaterial3d(style.slate.clone()),
            Transform::from_xyz(-0.55, 0.14, 0.35).with_rotation(Quat::from_rotation_y(0.24)),
        ));
        let seal_mat = surfaces.add(StandardMaterial {
            base_color: Color::srgba(0.22, 0.24, 0.30, 0.42),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.entity(gate).with_child((
            Mesh3d(meshes.add(Cuboid::new(3.0, 0.03, 1.6))),
            MeshMaterial3d(seal_mat),
            Transform::from_xyz(0.0, 0.02, 0.8),
            NotShadowCaster,
        ));
    }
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

fn spawn_monolith(
    commands: &mut Commands,
    parent: Entity,
    style: &Style,
    meshes: &mut Assets<Mesh>,
    surfaces: &mut Assets<Surface>,
    editions: &mut Assets<EditionMat>,
) {
    let root = commands
        .spawn((
            ChildOf(parent),
            Transform::from_xyz(LEADERBOARD_POS.x, 0.0, LEADERBOARD_POS.y)
                .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
            Visibility::default(),
        ))
        .id();
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(3.6, 0.32, 1.3))),
        MeshMaterial3d(style.wall_top.clone()),
        Transform::from_xyz(0.0, 0.16, 0.0),
    ));
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(2.7, 3.3, 0.56))),
        MeshMaterial3d(style.ink.clone()),
        Transform::from_xyz(0.0, 1.92, 0.0),
    ));
    let tablet_mat = editions.add(make_edition_mat(
        Color::srgb(0.24, 0.72, 0.76),
        LinearRgba::from(Color::srgb(0.22, 0.88, 0.82)) * 0.75,
        0.22,
        0.88,
        EditionKind::Foil,
        0.95,
        0.0,
    ));
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(2.15, 2.55, 0.08))),
        MeshMaterial3d(tablet_mat),
        Transform::from_xyz(0.0, 1.92, 0.28),
        NotShadowCaster,
    ));
    let pad_mat = surfaces.add(StandardMaterial {
        base_color: Color::srgba(0.22, 0.90, 0.84, 0.30),
        emissive: LinearRgba::from(Color::srgb(0.22, 0.90, 0.84)) * 0.8,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(3.0, 0.03, 1.8))),
        MeshMaterial3d(pad_mat),
        Transform::from_xyz(0.0, 0.025, 1.45),
        NotShadowCaster,
    ));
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
    let plinth = meshes.add(Cylinder::new(0.55, 0.42));
    let cap = meshes.add(Cylinder::new(0.66, 0.1));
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
        commands.entity(root).with_child((
            Mesh3d(plinth.clone()),
            MeshMaterial3d(style.wall.clone()),
            Transform::from_xyz(0.0, 0.21, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(cap.clone()),
            MeshMaterial3d(style.brass.clone()),
            Transform::from_xyz(0.0, 0.47, 0.0),
        ));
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
            Transform::from_xyz(PROFILE_MIRROR_POS.x, 0.0, PROFILE_MIRROR_POS.y)
                .with_rotation(Quat::from_rotation_y(PI)),
            Visibility::default(),
        ))
        .id();
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(3.2, 0.28, 1.15))),
        MeshMaterial3d(style.wall_top.clone()),
        Transform::from_xyz(0.0, 0.14, 0.0),
    ));
    for sx in [-1.15_f32, 1.15] {
        commands.entity(root).with_child((
            Mesh3d(meshes.add(Cuboid::new(0.34, 2.35, 0.42))),
            MeshMaterial3d(style.brass.clone()),
            Transform::from_xyz(sx, 1.32, 0.0),
        ));
    }
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(2.75, 0.26, 0.50))),
        MeshMaterial3d(style.brass.clone()),
        Transform::from_xyz(0.0, 2.52, 0.0),
    ));
    let glass = editions.add(make_edition_mat(
        cloak_color,
        LinearRgba::from(cloak_color) * 0.55,
        0.16,
        0.0,
        EditionKind::Holographic,
        1.1,
        0.2,
    ));
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(1.96, 2.15, 0.10))),
        MeshMaterial3d(glass),
        Transform::from_xyz(0.0, 1.32, 0.0),
        NotShadowCaster,
    ));
    let pad_mat = surfaces.add(StandardMaterial {
        base_color: cloak_color.with_alpha(0.34),
        emissive: LinearRgba::from(cloak_color) * 0.75,
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.entity(root).with_child((
        Mesh3d(meshes.add(Cuboid::new(2.6, 0.03, 1.7))),
        MeshMaterial3d(pad_mat),
        Transform::from_xyz(0.0, 0.025, 1.25),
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
    let post = meshes.add(Cuboid::new(0.36, 1.65, 0.36));
    let cap = meshes.add(Cuboid::new(0.62, 0.18, 0.62));
    let bulb = meshes.add(diamond_mesh(0.18, 0.24));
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
        commands.entity(root).with_child((
            Mesh3d(post.clone()),
            MeshMaterial3d(style.wall.clone()),
            Transform::from_xyz(0.0, 0.825, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(cap.clone()),
            MeshMaterial3d(style.wall_top.clone()),
            Transform::from_xyz(0.0, 1.98, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(bulb.clone()),
            MeshMaterial3d(glass.clone()),
            Transform::from_xyz(0.0, 1.78, 0.0),
            NotShadowCaster,
        ));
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
            Transform::from_xyz(0.0, 1.85, 0.0),
        ));
    }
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
    let rim = meshes.add(
        Torus::new(1.55, 1.85)
            .mesh()
            .major_resolution(16)
            .minor_resolution(4)
            .build(),
    );
    let base = meshes.add(Cylinder::new(1.75, 0.18));
    let water = meshes.add(Circle::new(1.52));
    for (i, &pos) in FOUNTAIN_POSITIONS.iter().enumerate() {
        let root = commands
            .spawn((
                ChildOf(parent),
                Transform::from_xyz(pos.x, 0.0, pos.y),
                Visibility::default(),
            ))
            .id();
        commands.entity(root).with_child((
            Mesh3d(base.clone()),
            MeshMaterial3d(if repaired {
                style.wall_top.clone()
            } else {
                style.slate.clone()
            }),
            Transform::from_xyz(0.0, 0.09, 0.0),
        ));
        commands.entity(root).with_child((
            Mesh3d(rim.clone()),
            MeshMaterial3d(if repaired {
                style.brass.clone()
            } else {
                style.wall.clone()
            }),
            Transform::from_xyz(0.0, 0.28, 0.0),
        ));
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
                Transform::from_xyz(0.0, 0.22, 0.0)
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
                Transform::from_xyz(0.0, 0.19, 0.0)
                    .with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
                NotShadowCaster,
            ));
        }
    }
}

fn animate_hub(
    time: Res<Time>,
    day_cycle: Res<DayCycle>,
    session: Res<Session>,
    mut bobs: Query<(&HubBob, &mut Transform)>,
    mut lights: Query<(&HubLanternLight, &mut PointLight), Without<DoorFlare>>,
    mut door_lights: Query<(&DoorFlare, &mut PointLight)>,
    veils: Query<(&DoorFlare, &MeshMaterial3d<FxMat>)>,
    mut fx_mats: ResMut<Assets<FxMat>>,
) {
    let t = time.elapsed_secs();
    for (bob, mut at) in &mut bobs {
        at.translation.y = bob.base_y + (t * 2.2 + bob.phase).sin() * 0.14;
        at.rotation = Quat::from_rotation_y(t * bob.spin + bob.phase);
    }
    let lamp = day_cycle.lantern_factor(0.1);
    for (light_info, mut light) in &mut lights {
        if !light_info.repaired {
            light.intensity = 0.0;
            continue;
        }
        let flicker = 0.92 + 0.08 * (t * 3.6 + light_info.phase).sin();
        light.intensity = (26_000.0 + 78_000.0 * lamp) * flicker;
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
) {
    if !session.in_hub()
        || session.run.phase != RunPhase::Playing
        || matches!(session.run.transition, TransitionPhase::GateIn { .. })
    {
        focus.set_if_neq(HubFocus::None);
        return;
    }
    if paused.0 || loadout.0 || *panel != Panel::None {
        return;
    }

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
    if !interact {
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
