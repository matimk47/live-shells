//! Active player profile, couch profile switching, cosmetic shader finishes, and local
//! leaderboard recording.

use std::collections::HashSet;
use std::hash::{BuildHasher, RandomState};
use std::time::SystemTime;

use bevy::prelude::*;

use crate::achievements;
use crate::online_boards::{LeaderboardService, NameClaim};
use crate::persistence::{
    CLOAK_PRESETS, LeaderboardEntry, Leaderboards, ProfileData, ProfileFinish, ProfilesIndex,
    load_leaderboards, load_or_migrate_profiles, sanitize_nickname, save_leaderboards,
    save_profile, save_profiles_index,
};
use crate::session::Session;
use crate::shading::{EditionKind, EditionMat, Surface, make_edition_mat};

/// The two halves of a callsign, for gamepad players who would rather not type. No pair is
/// longer than 14 characters, which leaves room for a number if the name is taken.
const CALLSIGN_FIRST: [&str; 32] = [
    "Salt", "Prism", "Drift", "Sand", "Bell", "Sun", "Canyon", "Jade", "Ash", "Mirror", "Ember",
    "Tide", "Cinder", "Dune", "Quartz", "Copper", "Ivory", "Amber", "Storm", "Frost", "Moss",
    "Reef", "Flint", "Dusk", "Dawn", "Coral", "Slate", "Gale", "Lantern", "Opal", "Thorn",
    "Harbor",
];
const CALLSIGN_SECOND: [&str; 32] = [
    "walker", "wright", "bearer", "runner", "keeper", "crest", "blade", "fin", "strider", "born",
    "dancer", "singer", "weaver", "rider", "glider", "smith", "seeker", "caller", "skipper",
    "drifter", "chaser", "heron", "fox", "moth", "wren", "lynx", "otter", "swift", "hawk", "finch",
    "crane", "spark",
];
/// Longest nickname, matching `sanitize_nickname`.
const NAME_CHARS: usize = 16;
/// How long a new name settles before the online board is asked for it.
const CLAIM_SETTLE_SECS: f32 = 2.0;
/// How long to wait after the board could not be reached.
const CLAIM_RETRY_SECS: f32 = 120.0;
/// Old runs sent along with a first claim, for the board to move to the new id.
const CLAIM_RUNS: usize = 60;

/// An unpredictable number: std seeds `RandomState` from the operating system.
fn random_u64() -> u64 {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    RandomState::new().hash_one(now)
}

fn random_key() -> String {
    format!("{:016x}{:016x}", random_u64(), random_u64())
}

pub fn random_callsign() -> String {
    let n = random_u64() as usize;
    let first = CALLSIGN_FIRST[n % CALLSIGN_FIRST.len()];
    let second = CALLSIGN_SECOND[(n / CALLSIGN_FIRST.len()) % CALLSIGN_SECOND.len()];
    format!("{first}{second}")
}

/// `wanted`, or with the first number after it that makes it a name nobody in `taken` has.
fn free_name<'a>(wanted: &str, taken: impl Iterator<Item = &'a str>) -> String {
    let taken: HashSet<String> = taken.map(str::to_ascii_lowercase).collect();
    if !taken.contains(&wanted.to_ascii_lowercase()) {
        return wanted.to_owned();
    }
    (2..)
        .map(|n: u32| {
            let n = n.to_string();
            let stem: String = wanted.chars().take(NAME_CHARS - n.len()).collect();
            format!("{}{n}", stem.trim_end())
        })
        .find(|name| !taken.contains(&name.to_ascii_lowercase()))
        .expect("there are more numbers than profiles")
}

#[derive(Resource)]
pub struct ProfileStore {
    pub index: ProfilesIndex,
    pub profiles: Vec<ProfileData>,
    pub boards: Leaderboards,
    /// Invalidates courtyard stations and the gallery on profile, name or unlock changes.
    pub revision: u64,
    /// Why a name is not the one asked for, shown on the profile page.
    pub notice: Option<String>,
    /// Profiles named this session, so the online board is told even before they have played.
    renamed: HashSet<String>,
}

impl ProfileStore {
    #[cfg(test)]
    pub fn memory() -> Self {
        Self {
            index: ProfilesIndex {
                active: "p1".into(),
                ids: vec!["p1".into()],
            },
            profiles: vec![ProfileData {
                key: random_key(),
                ..ProfileData::new("p1", "Tester", 0)
            }],
            boards: Leaderboards::default(),
            revision: 1,
            notice: None,
            renamed: HashSet::new(),
        }
    }

    pub fn load() -> Self {
        let (index, mut profiles) = load_or_migrate_profiles();
        for profile in &mut profiles {
            if achievements::backfill(profile) {
                save_profile(profile);
            }
        }
        let mut store = Self {
            index,
            profiles,
            boards: load_leaderboards(),
            revision: 1,
            notice: None,
            renamed: HashSet::new(),
        };
        store.give_identities();
        store
    }

    /// Profiles saved by older versions get a key and a name of their own, and their local runs
    /// move to the new id.
    fn give_identities(&mut self) {
        let mut moved = false;
        for i in 0..self.profiles.len() {
            let name = free_name(
                &self.profiles[i].nickname,
                self.profiles[..i].iter().map(|p| p.nickname.as_str()),
            );
            let profile = &mut self.profiles[i];
            let changed = profile.key.is_empty() || profile.nickname != name;
            if profile.key.is_empty() {
                profile.key = random_key();
            }
            profile.nickname = name;
            if changed {
                save_profile(profile);
            }
            let uid = profile.uid();
            for entry in &mut self.boards.entries {
                if entry.profile_id == profile.id {
                    entry.profile_id = uid.clone();
                    moved = true;
                }
            }
        }
        if moved {
            save_leaderboards(&self.boards);
        }
    }

    /// The current name of the player on this device with that leaderboard id.
    pub fn name_of(&self, uid: &str) -> Option<&str> {
        self.profiles
            .iter()
            .find(|p| p.uid() == uid)
            .map(|p| p.nickname.as_str())
    }

    /// The next profile whose name the online board does not have yet.
    fn next_claim(&self) -> Option<NameClaim> {
        self.profiles.iter().find_map(|p| {
            if p.nickname == p.claimed_name {
                return None;
            }
            let uid = p.uid();
            let runs: Vec<(String, u64, u64)> = self
                .boards
                .entries
                .iter()
                .filter(|e| e.profile_id == uid)
                .take(CLAIM_RUNS)
                .map(|e| (e.mode.clone(), e.seed, e.score))
                .collect();
            let wanted = self.renamed.contains(&p.id) || !p.claimed_name.is_empty();
            (wanted || !runs.is_empty()).then(|| NameClaim {
                key: p.key.clone(),
                uid,
                nickname: p.nickname.clone(),
                legacy_id: p.id.clone(),
                // Only a first claim has old runs to hand over.
                runs: if p.claimed_name.is_empty() {
                    runs
                } else {
                    Vec::new()
                },
            })
        })
    }

    /// Takes the board's answer, unless the player has renamed again since asking.
    fn confirm_name(&mut self, uid: &str, asked: &str, given: &str) {
        let Some(profile) = self
            .profiles
            .iter_mut()
            .find(|p| p.uid() == uid && p.nickname == asked)
        else {
            return;
        };
        let given = sanitize_nickname(given);
        profile.claimed_name = given.clone();
        if given != asked {
            self.notice = Some(format!(
                "Another player is called {asked}, so you are now {given}."
            ));
            profile.nickname = given;
            self.revision += 1;
        }
        save_profile(profile);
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
        self.notice = None;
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
        let wanted = nickname.map_or_else(random_callsign, sanitize_nickname);
        let name = free_name(&wanted, self.profiles.iter().map(|p| p.nickname.as_str()));
        let color_idx = self.profiles.len() % CLOAK_PRESETS.len();
        let mut profile = ProfileData::new(&id, &name, color_idx);
        profile.key = random_key();
        save_profile(&profile);
        self.renamed.insert(id.clone());
        self.notice = None;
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

    /// Renames the active profile. Too short a name is ignored, and a taken one is numbered.
    pub fn set_nickname(&mut self, raw: &str) {
        let letters = raw.chars().filter(char::is_ascii_alphanumeric).count();
        if letters < 2 {
            return;
        }
        let wanted = sanitize_nickname(raw);
        let active = self.active().id.clone();
        let name = free_name(
            &wanted,
            self.profiles
                .iter()
                .filter(|p| p.id != active)
                .map(|p| p.nickname.as_str()),
        );
        self.notice = (name != wanted)
            .then(|| format!("Another profile is called {wanted}, so this one is {name}."));
        let p = self.active_mut();
        if p.nickname != name {
            p.nickname = name;
            let snap = p.clone();
            self.renamed.insert(snap.id.clone());
            self.revision += 1;
            save_profile(&snap);
        }
    }

    pub fn random_nickname(&mut self) {
        self.set_nickname(&random_callsign());
    }

    pub fn cycle_cloak_color(&mut self, delta: isize) {
        let p = self.active_mut();
        let cur = CLOAK_PRESETS
            .iter()
            .position(|&(_, rgb)| rgb == p.cloak_color)
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(CLOAK_PRESETS.len() as isize) as usize;
        p.cloak_color = CLOAK_PRESETS[next].1;
        save_profile(p);
    }

    pub fn cycle_apparel(&mut self, slot: crate::wardrobe::Slot, delta: isize) {
        let next = slot.next(self.active(), delta);
        self.active_mut().outfit.0[slot as usize] = next;
        save_profile(self.active());
    }

    pub fn cycle_finish(&mut self, delta: isize) {
        let p = self.active_mut();
        p.finish = p.finish.step(delta);
        save_profile(p);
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
            (snap.uid(), snap.nickname)
        };
        self.boards.record(LeaderboardEntry {
            mode: mode.to_owned(),
            challenge: challenge.to_owned(),
            profile_id: id,
            profile_key: String::new(),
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
    appearance: Option<([u8; 3], ProfileFinish)>,
}

pub fn plugin(app: &mut App) {
    app.insert_resource(ProfileStore::load())
        .add_systems(Startup, (setup_cloak_materials, adopt_pending_runs))
        .add_systems(
            Update,
            (
                apply_cloak_appearance,
                animate_cloak_edition,
                record_finished_runs,
                sync_names,
            ),
        );
}

fn adopt_pending_runs(store: Res<ProfileStore>, mut online: ResMut<LeaderboardService>) {
    for p in &store.profiles {
        online.adopt_pending(&p.id, &p.uid(), &p.key);
    }
}

/// Tells the online board about new names, and takes the one it gives back.
fn sync_names(
    time: Res<Time<Real>>,
    mut store: ResMut<ProfileStore>,
    mut online: ResMut<LeaderboardService>,
    mut wait: Local<f32>,
    mut seen: Local<u64>,
) {
    if store.revision != *seen {
        *seen = store.revision;
        *wait = CLAIM_SETTLE_SECS;
    }
    match online.take_claim_reply() {
        Some(Some(reply)) => store.confirm_name(&reply.uid, &reply.asked, &reply.given),
        Some(None) => *wait = CLAIM_RETRY_SECS,
        None => {}
    }
    *wait -= time.delta_secs();
    if *wait > 0.0 || !online.can_claim() {
        return;
    }
    *wait = CLAIM_SETTLE_SECS;
    if let Some(claim) = store.next_claim() {
        online.claim_name(claim);
    }
}

fn record_finished_runs(
    mut session: ResMut<Session>,
    mut store: ResMut<ProfileStore>,
    mut online: ResMut<LeaderboardService>,
) {
    let Some(record) = session.run.pending_record.take() else {
        return;
    };
    let (profile_id, profile_key, nickname) = {
        let p = store.active();
        (p.uid(), p.key.clone(), p.nickname.clone())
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
        profile_key,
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
        appearance: None,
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
    let active = store.active();
    let appearance = (active.cloak_color, active.finish);
    if cloak.appearance == Some(appearance) {
        return;
    }
    cloak.appearance = Some(appearance);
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
    time: Res<Time<crate::player::SkaterClock>>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_profiles_share_a_name() {
        let mut store = ProfileStore::memory();
        store.set_nickname("Saltwalker");
        store.create_profile(Some("saltwalker"));
        assert_eq!(store.active().nickname, "saltwalker2");
        store.set_nickname("SALTWALKER");
        assert_eq!(store.active().nickname, "SALTWALKER2");
        assert!(store.notice.is_some());
        store.set_nickname("!");
        assert_eq!(store.active().nickname, "SALTWALKER2");

        let long = "ABCDEFGHIJKLMNOP";
        assert_eq!(free_name(long, [long].into_iter()), "ABCDEFGHIJKLMNO2");
    }

    #[test]
    fn callsigns_are_names_as_they_stand() {
        for first in CALLSIGN_FIRST {
            for second in CALLSIGN_SECOND {
                let name = format!("{first}{second}");
                assert!(name.len() <= NAME_CHARS - 2, "{name}");
                assert_eq!(sanitize_nickname(&name), name);
            }
        }
    }

    #[test]
    fn a_name_is_claimed_until_the_board_has_it() {
        let mut store = ProfileStore::memory();
        assert!(store.next_claim().is_none());
        store.set_nickname("Saltwalker");
        let claim = store.next_claim().expect("a new name");
        assert_eq!(claim.uid.len(), 32);
        store.confirm_name(&claim.uid, &claim.nickname, "Saltwalker2");
        assert_eq!(store.active().nickname, "Saltwalker2");
        assert!(store.next_claim().is_none());
    }
}
