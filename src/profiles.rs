//! Active player profile, couch profile switching, cosmetic shader finishes, and local
//! leaderboard recording.

use bevy::prelude::*;

use crate::achievements;
use crate::online_boards::LeaderboardService;
use crate::persistence::{
    CLOAK_PRESETS, LeaderboardEntry, Leaderboards, ProfileData, ProfileFinish, ProfilesIndex,
    load_leaderboards, load_or_migrate_profiles, sanitize_nickname, save_leaderboards,
    save_profile, save_profiles_index,
};
use crate::session::Session;
use crate::shading::{EditionKind, EditionMat, Surface, make_edition_mat};

/// Architectural callsigns for gamepad-only couch players who prefer not to type.
const CALLSIGNS: &[&str] = &[
    "Saltwalker",
    "Prismwright",
    "Driftbearer",
    "Sandrunner",
    "Bellkeeper",
    "Suncrest",
    "Canyonblade",
    "Jadefin",
    "Ashstrider",
    "Mirrorborn",
];

#[derive(Resource)]
pub struct ProfileStore {
    pub index: ProfilesIndex,
    pub profiles: Vec<ProfileData>,
    pub boards: Leaderboards,
    /// Bumped whenever the active profile or its cloak/finish changes.
    pub revision: u64,
    next_callsign: usize,
}

impl ProfileStore {
    #[cfg(test)]
    pub fn memory() -> Self {
        Self {
            index: ProfilesIndex {
                active: "p1".into(),
                ids: vec!["p1".into()],
            },
            profiles: vec![ProfileData::new("p1", "Tester", 0)],
            boards: Leaderboards::default(),
            revision: 1,
            next_callsign: 0,
        }
    }

    pub fn load() -> Self {
        let (index, mut profiles) = load_or_migrate_profiles();
        for profile in &mut profiles {
            if achievements::backfill(profile) {
                save_profile(profile);
            }
        }
        let boards = load_leaderboards();
        Self {
            index,
            profiles,
            boards,
            revision: 1,
            next_callsign: 0,
        }
    }

    pub fn active(&self) -> &ProfileData {
        self.profiles
            .iter()
            .find(|p| p.id == self.index.active)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut ProfileData {
        let active_id = self.index.active.clone();
        if let Some(pos) = self.profiles.iter().position(|p| p.id == active_id) {
            &mut self.profiles[pos]
        } else {
            &mut self.profiles[0]
        }
    }

    pub fn switch_by_delta(&mut self, delta: isize) {
        if self.profiles.len() <= 1 {
            return;
        }
        let cur = self
            .profiles
            .iter()
            .position(|p| p.id == self.index.active)
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(self.profiles.len() as isize) as usize;
        self.index.active = self.profiles[next].id.clone();
        self.revision += 1;
        save_profiles_index(&self.index);
    }

    pub fn create_profile(&mut self, nickname: Option<&str>) {
        let mut n = self.profiles.len() + 1;
        let id = loop {
            let candidate = format!("p{n}");
            if !self.profiles.iter().any(|p| p.id == candidate) {
                break candidate;
            }
            n += 1;
        };
        let name = nickname.unwrap_or_else(|| {
            let pick = CALLSIGNS[self.next_callsign % CALLSIGNS.len()];
            self.next_callsign += 1;
            pick
        });
        let color_idx = self.profiles.len() % CLOAK_PRESETS.len();
        let profile = ProfileData::new(&id, name, color_idx);
        save_profile(&profile);
        self.profiles.push(profile);
        self.index.ids = self.profiles.iter().map(|p| p.id.clone()).collect();
        self.index.active = id;
        self.revision += 1;
        save_profiles_index(&self.index);
    }

    pub fn delete_active(&mut self) -> bool {
        if self.profiles.len() <= 1 {
            return false;
        }
        let active_id = self.index.active.clone();
        self.profiles.retain(|p| p.id != active_id);
        self.index.ids = self.profiles.iter().map(|p| p.id.clone()).collect();
        self.index.active = self.profiles[0].id.clone();
        self.revision += 1;
        save_profiles_index(&self.index);
        true
    }

    pub fn set_nickname(&mut self, raw: &str) {
        let clean = sanitize_nickname(raw);
        let p = self.active_mut();
        if p.nickname != clean {
            p.nickname = clean;
            let snap = p.clone();
            self.revision += 1;
            save_profile(&snap);
        }
    }

    pub fn random_nickname(&mut self) {
        let name = CALLSIGNS[self.next_callsign % CALLSIGNS.len()];
        self.next_callsign += 1;
        self.set_nickname(name);
    }

    pub fn cycle_cloak_color(&mut self, delta: isize) {
        let p = self.active_mut();
        let cur = CLOAK_PRESETS
            .iter()
            .position(|&(_, rgb)| rgb == p.cloak_color)
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(CLOAK_PRESETS.len() as isize) as usize;
        p.cloak_color = CLOAK_PRESETS[next].1;
        let snap = p.clone();
        self.revision += 1;
        save_profile(&snap);
    }

    pub fn cycle_finish(&mut self, delta: isize) {
        let p = self.active_mut();
        p.finish = p.finish.step(delta);
        let snap = p.clone();
        self.revision += 1;
        save_profile(&snap);
    }

    pub fn cloak_color_name(&self) -> &'static str {
        let rgb = self.active().cloak_color;
        CLOAK_PRESETS
            .iter()
            .find(|&&(_, c)| c == rgb)
            .map_or("Custom", |&(name, _)| name)
    }

    pub fn record_run(
        &mut self,
        mode: &str,
        challenge: &str,
        score: u64,
        depth: u32,
        best_combo: u32,
        duration_secs: u32,
        seed: u64,
        shells: Vec<String>,
    ) {
        let (id, nick) = {
            let p = self.active_mut();
            p.best_score = p.best_score.max(score);
            p.best_depth = p.best_depth.max(depth);
            p.best_combo = p.best_combo.max(best_combo);
            let snap = p.clone();
            save_profile(&snap);
            (snap.id, snap.nickname)
        };
        self.boards.record(LeaderboardEntry {
            mode: mode.to_owned(),
            challenge: challenge.to_owned(),
            profile_id: id,
            nickname: nick,
            score,
            depth,
            best_combo,
            duration_secs,
            seed,
            shells,
        });
        save_leaderboards(&self.boards);
    }
}

/// Marker placed on every skater mesh that carries the cloak/hood/sleeve material so finish
/// shaders (`Silver`, `Gold`, `Holographic`, `Polychrome`, `Negative`) apply live.
#[derive(Component)]
pub struct CloakPart;

#[derive(Resource)]
struct CloakMaterials {
    matte: Handle<Surface>,
    edition: Handle<EditionMat>,
    last_revision: u64,
}

pub fn plugin(app: &mut App) {
    app.insert_resource(ProfileStore::load())
        .add_systems(Startup, setup_cloak_materials)
        .add_systems(
            Update,
            (
                apply_cloak_appearance,
                animate_cloak_edition,
                record_finished_runs,
            ),
        );
}

fn record_finished_runs(
    mut session: ResMut<Session>,
    mut store: ResMut<ProfileStore>,
    mut online: ResMut<LeaderboardService>,
) {
    let Some(record) = session.run.pending_record.take() else {
        return;
    };
    let (profile_id, nickname) = {
        let p = store.active();
        (p.id.clone(), p.nickname.clone())
    };
    store.record_run(
        &record.mode,
        &record.challenge,
        record.score,
        record.depth,
        record.best_combo,
        record.duration_secs,
        record.seed,
        record.shells.clone(),
    );
    online.queue_submit(LeaderboardEntry {
        mode: record.mode,
        challenge: record.challenge,
        profile_id,
        nickname,
        score: record.score,
        depth: record.depth,
        best_combo: record.best_combo,
        duration_secs: record.duration_secs,
        seed: record.seed,
        shells: record.shells,
    });
}

fn setup_cloak_materials(
    mut commands: Commands,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
) {
    let matte = surfaces.add(Surface {
        base_color: Color::srgb_u8(0xFA, 0xF7, 0xF0),
        perceptual_roughness: 0.85,
        metallic: 0.0,
        ..default()
    });
    let edition = editions.add(make_edition_mat(
        Color::srgb_u8(0xFA, 0xF7, 0xF0),
        LinearRgba::BLACK,
        0.52,
        0.0,
        EditionKind::Foil,
        0.85,
        0.0,
    ));
    commands.insert_resource(CloakMaterials {
        matte,
        edition,
        last_revision: 0,
    });
}

fn apply_cloak_appearance(
    store: Res<ProfileStore>,
    mut cloak: ResMut<CloakMaterials>,
    mut surfaces: ResMut<Assets<Surface>>,
    mut editions: ResMut<Assets<EditionMat>>,
    parts: Query<Entity, With<CloakPart>>,
    mut commands: Commands,
) {
    if cloak.last_revision == store.revision {
        return;
    }
    cloak.last_revision = store.revision;
    let active = store.active();
    let base_color = Color::srgb_u8(
        active.cloak_color[0],
        active.cloak_color[1],
        active.cloak_color[2],
    );

    if let Some(mut mat) = surfaces.get_mut(&cloak.matte) {
        mat.base_color = base_color;
    }

    match active.finish {
        ProfileFinish::Matte => {
            for entity in &parts {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<EditionMat>>()
                    .insert(MeshMaterial3d(cloak.matte.clone()));
            }
        }
        finish => {
            let (kind, color, intensity, hue) = match finish {
                ProfileFinish::Silver => (
                    EditionKind::Foil,
                    Color::srgb_u8(0xD8, 0xE2, 0xEE),
                    0.95,
                    0.0,
                ),
                ProfileFinish::Gold => (
                    EditionKind::Foil,
                    Color::srgb_u8(0xF0, 0xC8, 0x6A),
                    1.05,
                    0.12,
                ),
                ProfileFinish::Holographic => (EditionKind::Holographic, base_color, 0.9, 0.0),
                ProfileFinish::Polychrome => (EditionKind::Polychrome, base_color, 0.9, 0.0),
                ProfileFinish::Negative => (EditionKind::Negative, base_color, 0.95, 0.0),
                ProfileFinish::Matte => unreachable!(),
            };
            if let Some(mut mat) = editions.get_mut(&cloak.edition) {
                mat.base.base_color = color;
                let (metallic, roughness) = match finish {
                    ProfileFinish::Silver | ProfileFinish::Gold => (0.94, 0.20),
                    _ => (0.0, 0.52),
                };
                mat.base.metallic = metallic;
                mat.base.perceptual_roughness = roughness;
                mat.extension.data.params.x = kind.index();
                mat.extension.data.params.y = intensity;
                mat.extension.data.params.w = hue;
            }
            for entity in &parts {
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<Surface>>()
                    .insert(MeshMaterial3d(cloak.edition.clone()));
            }
        }
    }
}

fn animate_cloak_edition(
    time: Res<Time>,
    store: Res<ProfileStore>,
    cloak: Res<CloakMaterials>,
    mut editions: ResMut<Assets<EditionMat>>,
) {
    if store.active().finish == ProfileFinish::Matte {
        return;
    }
    if let Some(mut mat) = editions.get_mut(&cloak.edition) {
        mat.extension.data.params.z = time.elapsed_secs();
    }
}
