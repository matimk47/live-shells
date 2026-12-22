//! Zero-dependency auto-save, profiles, cosmetics, local leaderboards, and global settings
//! under the platform's data folder (`live-shells/`).

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use crate::player::{DEFAULT_SHELL_SPEED, SLOWEST_SHELLS, ShellStyle};

/// Persistent run state saved on every clearing transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSave {
    pub seed: u64,
    pub region: usize,
    pub depth: u32,
    pub best_depth: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub score: u64,
    pub best_score: u64,
    pub best_combo: u32,
    pub played_millis: u64,
    pub damage_taken: u32,
    pub petals: u8,
    pub shells: Vec<String>,
    pub mods: Vec<String>,
    /// Every shell equipped during the run. Saves from before this have none.
    pub equipped: Vec<String>,
    /// The clearing was entered through a Risk door.
    pub risky: bool,
    /// The clip slot the next reward replaces once there is no new one.
    pub next_replace: usize,
    /// Wardens already faced in the current rotation bag.
    pub seen_wardens: Vec<String>,
    /// Last Warden faced, avoided when the bag reshuffles.
    pub last_warden: Option<String>,
}

impl RunSave {
    /// Human-readable line-based encoding (zero external dependencies).
    pub fn encode(&self) -> String {
        let mut out = String::new();
        out.push_str("version=1\n");
        out.push_str(&format!("seed={}\n", self.seed));
        out.push_str(&format!("region={}\n", self.region));
        out.push_str(&format!("depth={}\n", self.depth));
        out.push_str(&format!("best_depth={}\n", self.best_depth));
        out.push_str(&format!("streak={}\n", self.streak));
        out.push_str(&format!("best_streak={}\n", self.best_streak));
        out.push_str(&format!("score={}\n", self.score));
        out.push_str(&format!("best_score={}\n", self.best_score));
        out.push_str(&format!("best_combo={}\n", self.best_combo));
        out.push_str(&format!("played_millis={}\n", self.played_millis));
        out.push_str(&format!("damage_taken={}\n", self.damage_taken));
        out.push_str(&format!("petals={}\n", self.petals));
        out.push_str(&format!("shells={}\n", self.shells.join(",")));
        out.push_str(&format!("mods={}\n", self.mods.join(",")));
        out.push_str(&format!("equipped={}\n", self.equipped.join(",")));
        out.push_str(&format!("risky={}\n", self.risky));
        out.push_str(&format!("next_replace={}\n", self.next_replace));
        out.push_str(&format!("seen_wardens={}\n", self.seen_wardens.join(",")));
        if let Some(last) = &self.last_warden {
            out.push_str(&format!("last_warden={last}\n"));
        }
        out
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut seed = 1u64;
        let mut region = 0usize;
        let mut depth = 0u32;
        let mut best_depth = 0u32;
        let mut streak = 0u32;
        let mut best_streak = 0u32;
        let mut score = 0u64;
        let mut best_score = 0u64;
        let mut best_combo = 0u32;
        let mut played_millis = 0u64;
        let mut damage_taken = 0u32;
        let mut petals = 3u8;
        let mut shells = Vec::new();
        let mut mods = Vec::new();
        let mut equipped = Vec::new();
        let mut risky = false;
        let mut next_replace = 0usize;
        let mut seen_wardens = Vec::new();
        let mut last_warden = None;
        let mut saw_version = false;

        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, val) = line.split_once('=')?;
            match key.trim() {
                "version" => {
                    if val.trim() != "1" {
                        return None;
                    }
                    saw_version = true;
                }
                "seed" => seed = val.trim().parse().ok()?,
                "region" => region = val.trim().parse().ok()?,
                "depth" => depth = val.trim().parse().ok()?,
                "best_depth" => best_depth = val.trim().parse().ok()?,
                "streak" => streak = val.trim().parse().ok()?,
                "best_streak" => best_streak = val.trim().parse().ok()?,
                "score" => score = val.trim().parse().ok()?,
                "best_score" => best_score = val.trim().parse().ok()?,
                "best_combo" => best_combo = val.trim().parse().ok()?,
                "played_millis" => played_millis = val.trim().parse().ok()?,
                "damage_taken" => damage_taken = val.trim().parse().ok()?,
                "petals" => petals = val.trim().parse::<u8>().ok()?.clamp(1, 3),
                "shells" => shells = list(val),
                "mods" => mods = list(val),
                "equipped" => equipped = list(val),
                "risky" => risky = val.trim().parse().ok()?,
                "next_replace" => next_replace = val.trim().parse().ok()?,
                "seen_wardens" => seen_wardens = list(val),
                "last_warden" => {
                    let trimmed = val.trim();
                    last_warden = (!trimmed.is_empty()).then(|| trimmed.to_owned());
                }
                _ => {}
            }
        }
        saw_version.then_some(Self {
            seed,
            region,
            depth,
            best_depth,
            streak,
            best_streak,
            score,
            best_score,
            best_combo,
            played_millis,
            damage_taken,
            petals,
            shells,
            mods,
            equipped,
            risky,
            next_replace,
            seen_wardens,
            last_warden,
        })
    }
}

/// A comma-separated list of ids.
fn list(val: &str) -> Vec<String> {
    val.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// A `live-shells` folder where this platform keeps application data: `%APPDATA%` on Windows,
/// `~/Library/Application Support` on macOS and `~/.local/share` elsewhere. `$XDG_DATA_HOME`
/// overrides all three.
fn data_dir() -> Option<PathBuf> {
    // Tests start and finish real runs; they must never touch the player's saves.
    if cfg!(test) {
        return None;
    }
    let var = |name| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let base = var("XDG_DATA_HOME").or_else(|| {
        if cfg!(windows) {
            var("APPDATA")
        } else if cfg!(target_os = "macos") {
            Some(var("HOME")?.join("Library/Application Support"))
        } else {
            Some(var("HOME")?.join(".local/share"))
        }
    })?;
    Some(base.join("live-shells"))
}

/// Where the active run is saved (profile-scoped when `profile_id` is provided).
pub fn save_path() -> Option<PathBuf> {
    Some(data_dir()?.join("run.save"))
}

pub fn profile_save_path(profile_id: &str) -> Option<PathBuf> {
    Some(profiles_dir()?.join(profile_id).join("run.save"))
}

fn profiles_dir() -> Option<PathBuf> {
    Some(data_dir()?.join("profiles"))
}

fn profiles_index_path() -> Option<PathBuf> {
    Some(data_dir()?.join("profiles.index"))
}

fn profile_data_path(profile_id: &str) -> Option<PathBuf> {
    Some(profiles_dir()?.join(profile_id).join("profile.dat"))
}

fn leaderboards_path() -> Option<PathBuf> {
    Some(data_dir()?.join("leaderboards.dat"))
}

fn pending_scores_path() -> Option<PathBuf> {
    Some(data_dir()?.join("pending_scores.dat"))
}

pub fn load_pending_scores() -> Vec<LeaderboardEntry> {
    let Some(path) = pending_scores_path() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|l| LeaderboardEntry::decode_line(l.trim()))
        .collect()
}

pub fn save_pending_scores(entries: &[LeaderboardEntry]) {
    let Some(path) = pending_scores_path() else {
        return;
    };
    let mut out = String::from("version=1\n");
    for entry in entries {
        out.push_str(&entry.encode_line());
        out.push('\n');
    }
    write_atomically(&path, &out);
}

pub fn save(run: &RunSave) {
    if let Some(index) = load_profiles_index()
        && let Some(path) = profile_save_path(&index.active)
    {
        write_atomically(&path, &run.encode());
        return;
    }
    if let Some(path) = save_path() {
        write_atomically(&path, &run.encode());
    }
}

pub fn load_for_profile(profile_id: &str) -> Option<RunSave> {
    let text = std::fs::read_to_string(profile_save_path(profile_id)?).ok()?;
    RunSave::decode(&text)
}

pub fn save_for_profile(profile_id: &str, run: &RunSave) {
    if let Some(path) = profile_save_path(profile_id) {
        write_atomically(&path, &run.encode());
    }
}

/// Cosmetic shader finish applied to the skater's cloak, hood, and sleeves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ProfileFinish {
    #[default]
    Matte,
    Silver,
    Gold,
    Holographic,
    Polychrome,
    Negative,
}

impl ProfileFinish {
    pub const ALL: [Self; 6] = [
        Self::Matte,
        Self::Silver,
        Self::Gold,
        Self::Holographic,
        Self::Polychrome,
        Self::Negative,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matte => "matte",
            Self::Silver => "silver",
            Self::Gold => "gold",
            Self::Holographic => "holographic",
            Self::Polychrome => "polychrome",
            Self::Negative => "negative",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Matte => "Matte",
            Self::Silver => "Silver Foil",
            Self::Gold => "Gold Foil",
            Self::Holographic => "Holographic",
            Self::Polychrome => "Rainbow",
            Self::Negative => "Inverted",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "silver" => Self::Silver,
            "gold" => Self::Gold,
            "holographic" => Self::Holographic,
            "polychrome" => Self::Polychrome,
            "negative" => Self::Negative,
            _ => Self::Matte,
        }
    }
}

/// Curated matte cloak palette presets (name, sRGB `[r, g, b]`).
pub const CLOAK_PRESETS: [(&str, [u8; 3]); 7] = [
    ("Ivory", [0xFA, 0xF7, 0xF0]),
    ("Jade", [0x6E, 0xB8, 0x9C]),
    ("Ochre", [0xDF, 0xA8, 0x58]),
    ("Indigo", [0x68, 0x7A, 0xC4]),
    ("Terracotta", [0xC9, 0x74, 0x5A]),
    ("Rose", [0xD4, 0x82, 0x9B]),
    ("Salt", [0xB8, 0xC6, 0xD8]),
];

/// Keeps nicknames printable ASCII (matching embedded fonts), 2–16 chars, no delimiters.
pub fn sanitize_nickname(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .collect();
    let trimmed = cleaned.trim();
    let capped: String = trimmed.chars().take(16).collect();
    if capped.chars().count() >= 2 {
        capped
    } else {
        "Skater".into()
    }
}

/// Per-profile metadata: nickname, cosmetics, progression, and lifetime stats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileData {
    /// Names this profile's folder on this device; other devices have the same ones.
    pub id: String,
    /// Random and private. It proves to the leaderboard that a rename comes from the owner.
    pub key: String,
    pub nickname: String,
    /// The nickname the online leaderboard last confirmed, or empty.
    pub claimed_name: String,
    pub cloak_color: [u8; 3],
    pub finish: ProfileFinish,
    pub outfit: crate::wardrobe::Outfit,
    pub achievements: BTreeSet<String>,
    pub hub_repairs: BTreeSet<String>,
    pub best_depth: u32,
    pub best_score: u64,
    pub best_combo: u32,
    pub best_streak: u32,
    pub runs_completed: u32,
    pub has_legacy_stats: bool,
    /// Highest counted clear for the current resumable run, keyed by its seed.
    pub cleared_checkpoint: Option<(u64, u32)>,
    /// Seed of the most recent resumable run already counted as a defeat.
    pub defeated_run_seed: Option<u64>,
    pub wardens_defeated: u32,
    /// Counters and bests the achievements are measured against, by `Stat::key`.
    pub stats: BTreeMap<String, u64>,
    /// Every shell carried in any run.
    pub shells_seen: BTreeSet<String>,
}

impl ProfileData {
    pub fn new(id: impl Into<String>, nickname: &str, color_idx: usize) -> Self {
        let (_, cloak_color) = CLOAK_PRESETS[color_idx % CLOAK_PRESETS.len()];
        Self {
            id: id.into(),
            key: String::new(),
            claimed_name: String::new(),
            nickname: sanitize_nickname(nickname),
            cloak_color,
            finish: ProfileFinish::Matte,
            outfit: Default::default(),
            achievements: BTreeSet::new(),
            hub_repairs: BTreeSet::new(),
            best_depth: 0,
            best_score: 0,
            best_combo: 0,
            best_streak: 0,
            runs_completed: 0,
            has_legacy_stats: false,
            cleared_checkpoint: None,
            defeated_run_seed: None,
            wardens_defeated: 0,
            stats: BTreeMap::new(),
            shells_seen: BTreeSet::new(),
        }
    }

    /// The id the leaderboard knows this profile by, on every device and under every name.
    pub fn uid(&self) -> String {
        crate::online_boards::public_id(&self.key)
    }

    pub fn encode(&self) -> String {
        let mut out = String::new();
        out.push_str("version=1\n");
        out.push_str(&format!("id={}\n", self.id));
        out.push_str(&format!("key={}\n", self.key));
        out.push_str(&format!("claimed={}\n", self.claimed_name));
        out.push_str(&format!("nickname={}\n", sanitize_nickname(&self.nickname)));
        out.push_str(&format!(
            "cloak={},{},{}\n",
            self.cloak_color[0], self.cloak_color[1], self.cloak_color[2]
        ));
        out.push_str(&format!(
            "outfit={}\n",
            self.outfit.0.map(|p| p.name()).join(",")
        ));
        out.push_str(&format!("finish={}\n", self.finish.as_str()));
        out.push_str(&format!(
            "achievements={}\n",
            self.achievements
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        ));
        out.push_str(&format!(
            "hub_repairs={}\n",
            self.hub_repairs
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        ));
        out.push_str(&format!("best_depth={}\n", self.best_depth));
        out.push_str(&format!("best_score={}\n", self.best_score));
        out.push_str(&format!("best_combo={}\n", self.best_combo));
        out.push_str(&format!("best_streak={}\n", self.best_streak));
        out.push_str(&format!("runs_completed={}\n", self.runs_completed));
        out.push_str(&format!("has_legacy_stats={}\n", self.has_legacy_stats));
        if let Some((seed, depth)) = self.cleared_checkpoint {
            out.push_str(&format!("cleared_checkpoint={seed},{depth}\n"));
        }
        if let Some(seed) = self.defeated_run_seed {
            out.push_str(&format!("defeated_run_seed={seed}\n"));
        }
        out.push_str(&format!("wardens_defeated={}\n", self.wardens_defeated));
        out.push_str(&format!(
            "stats={}\n",
            self.stats
                .iter()
                .map(|(key, value)| format!("{key}:{value}"))
                .collect::<Vec<_>>()
                .join(",")
        ));
        out.push_str(&format!(
            "shells_seen={}\n",
            self.shells_seen
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(",")
        ));
        out
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut profile = Self::new("p1", "Skater", 0);
        let mut has_legacy_stats = None;
        let mut saw_version = false;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, val) = line.split_once('=')?;
            match key.trim() {
                "version" => {
                    if val.trim() != "1" {
                        return None;
                    }
                    saw_version = true;
                }
                "id" => {
                    let id = val.trim();
                    if !id.is_empty() {
                        profile.id = id.to_owned();
                    }
                }
                "nickname" => profile.nickname = sanitize_nickname(val),
                "key" => profile.key = val.trim().to_owned(),
                "claimed" => profile.claimed_name = val.trim().to_owned(),
                "cloak" => {
                    let parts: Vec<u8> = val
                        .split(',')
                        .filter_map(|p| p.trim().parse().ok())
                        .collect();
                    if parts.len() == 3 {
                        profile.cloak_color = [parts[0], parts[1], parts[2]];
                    }
                }
                "outfit" => profile.outfit = crate::wardrobe::Outfit::decode(val),
                "finish" => profile.finish = ProfileFinish::parse(val),
                "achievements" => profile.achievements = list(val).into_iter().collect(),
                "hub_repairs" => profile.hub_repairs = list(val).into_iter().collect(),
                "best_depth" => profile.best_depth = val.trim().parse().ok()?,
                "best_score" => profile.best_score = val.trim().parse().ok()?,
                "best_combo" => profile.best_combo = val.trim().parse().ok()?,
                "best_streak" => profile.best_streak = val.trim().parse().ok()?,
                "cleared_checkpoint" => {
                    profile.cleared_checkpoint = val
                        .split_once(',')
                        .and_then(|(seed, depth)| Some((seed.parse().ok()?, depth.parse().ok()?)));
                }
                "has_legacy_stats" => has_legacy_stats = val.trim().parse().ok(),
                "defeated_run_seed" => profile.defeated_run_seed = val.trim().parse().ok(),
                "runs_completed" => profile.runs_completed = val.trim().parse().ok()?,
                "wardens_defeated" => profile.wardens_defeated = val.trim().parse().ok()?,
                // A damaged counter is dropped on its own rather than losing the profile.
                "stats" => {
                    profile.stats = list(val)
                        .iter()
                        .filter_map(|pair| {
                            let (key, value) = pair.split_once(':')?;
                            Some((key.to_owned(), value.parse().ok()?))
                        })
                        .collect();
                }
                "shells_seen" => profile.shells_seen = list(val).into_iter().collect(),
                _ => {}
            }
        }
        profile.has_legacy_stats = has_legacy_stats.unwrap_or_else(|| {
            profile.best_depth > 0
                || profile.best_streak > 0
                || profile.runs_completed > 0
                || !profile.achievements.is_empty()
                || profile.stats.get("chambers").is_some_and(|&n| n > 0)
        });
        saw_version.then_some(profile)
    }
}

/// Which profiles exist and which one is active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilesIndex {
    pub active: String,
    pub ids: Vec<String>,
}

impl ProfilesIndex {
    pub fn encode(&self) -> String {
        format!(
            "version=1\nactive={}\nids={}\n",
            self.active,
            self.ids.join(",")
        )
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut active = String::new();
        let mut ids = Vec::new();
        let mut saw_version = false;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, val) = line.split_once('=')?;
            match key.trim() {
                "version" => {
                    if val.trim() != "1" {
                        return None;
                    }
                    saw_version = true;
                }
                "active" => active = val.trim().to_owned(),
                "ids" => ids = list(val),
                _ => {}
            }
        }
        if !saw_version || ids.is_empty() {
            return None;
        }
        if !ids.contains(&active) {
            active = ids[0].clone();
        }
        Some(Self { active, ids })
    }
}

pub fn load_profiles_index() -> Option<ProfilesIndex> {
    let text = std::fs::read_to_string(profiles_index_path()?).ok()?;
    ProfilesIndex::decode(&text)
}

pub fn save_profiles_index(index: &ProfilesIndex) {
    if let Some(path) = profiles_index_path() {
        write_atomically(&path, &index.encode());
    }
}

pub fn load_profile(id: &str) -> Option<ProfileData> {
    let text = std::fs::read_to_string(profile_data_path(id)?).ok()?;
    ProfileData::decode(&text)
}

pub fn save_profile(profile: &ProfileData) {
    if let Some(path) = profile_data_path(&profile.id) {
        write_atomically(&path, &profile.encode());
    }
}

/// Ensures at least one profile exists, migrating a legacy `live-shells/run.save` into `p1`.
pub fn load_or_migrate_profiles() -> (ProfilesIndex, Vec<ProfileData>) {
    if let Some(index) = load_profiles_index() {
        let mut profiles = Vec::new();
        for id in &index.ids {
            if let Some(p) = load_profile(id) {
                profiles.push(p);
            }
        }
        if !profiles.is_empty() {
            let active = if profiles.iter().any(|p| p.id == index.active) {
                index.active
            } else {
                profiles[0].id.clone()
            };
            let ids = profiles.iter().map(|p| p.id.clone()).collect();
            return (ProfilesIndex { active, ids }, profiles);
        }
    }
    let mut default = ProfileData::new("p1", &crate::profiles::random_callsign(), 0);
    if let Some(legacy) = save_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| RunSave::decode(&t))
    {
        default.has_legacy_stats = true;
        default.best_depth = legacy.best_depth;
        default.best_score = legacy.best_score;
        default.best_combo = legacy.best_combo;
        default.best_streak = legacy.best_streak;
        save_for_profile(&default.id, &legacy);
    }
    let index = ProfilesIndex {
        active: default.id.clone(),
        ids: vec![default.id.clone()],
    };
    save_profile(&default);
    save_profiles_index(&index);
    (index, vec![default])
}

/// One recorded run entry for local (and future global) leaderboards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeaderboardEntry {
    pub mode: String,
    pub challenge: String,
    /// The player's public id, the same however often they rename.
    pub profile_id: String,
    /// The private key behind `profile_id`, only on runs waiting to upload.
    pub profile_key: String,
    pub nickname: String,
    pub score: u64,
    pub depth: u32,
    pub best_combo: u32,
    pub duration_secs: u32,
    pub seed: u64,
    pub shells: Vec<String>,
}

impl LeaderboardEntry {
    fn encode_line(&self) -> String {
        let mut line = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.mode.replace('|', ""),
            self.challenge.replace('|', ""),
            self.profile_id.replace('|', ""),
            sanitize_nickname(&self.nickname),
            self.score,
            self.depth,
            self.best_combo,
            self.duration_secs,
            self.seed,
            self.shells.join(","),
        );
        if !self.profile_key.is_empty() {
            line.push('|');
            line.push_str(&self.profile_key);
        }
        line
    }

    fn decode_line(line: &str) -> Option<Self> {
        let parts: Vec<&str> = line.split('|').collect();
        if !(10..=11).contains(&parts.len()) {
            return None;
        }
        Some(Self {
            mode: parts[0].to_owned(),
            challenge: parts[1].to_owned(),
            profile_id: parts[2].to_owned(),
            profile_key: parts.get(10).map_or_else(String::new, |&k| k.to_owned()),
            nickname: sanitize_nickname(parts[3]),
            score: parts[4].parse().ok()?,
            depth: parts[5].parse().ok()?,
            best_combo: parts[6].parse().ok()?,
            duration_secs: parts[7].parse().ok()?,
            seed: parts[8].parse().ok()?,
            shells: list(parts[9]),
        })
    }
}

/// Lines one player may hold on a board. The Worker applies the same cap.
pub const PLAYER_PLACES: usize = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leaderboards {
    pub entries: Vec<LeaderboardEntry>,
}

impl Leaderboards {
    pub fn record(&mut self, entry: LeaderboardEntry) {
        self.entries.push(entry);
        self.entries
            .sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.depth.cmp(&a.depth)));
        if self.entries.len() > 200 {
            self.entries.truncate(200);
        }
    }

    /// The mode's best runs, challenges and all, at most `PLAYER_PLACES` for any one player.
    /// With a `seed`, only runs of it count.
    pub fn top(&self, mode: &str, seed: Option<u64>, limit: usize) -> Vec<&LeaderboardEntry> {
        let mut places: BTreeMap<&str, usize> = BTreeMap::new();
        self.entries
            .iter()
            .filter(|e| e.mode == mode && seed.is_none_or(|seed| e.seed == seed))
            .filter(|e| {
                let taken = places.entry(&e.profile_id).or_default();
                *taken += 1;
                *taken <= PLAYER_PLACES
            })
            .take(limit)
            .collect()
    }

    pub fn encode(&self) -> String {
        let mut out = String::from("version=1\n");
        for e in &self.entries {
            out.push_str(&e.encode_line());
            out.push('\n');
        }
        out
    }

    pub fn decode(text: &str) -> Self {
        let mut entries = Vec::new();
        for (idx, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || (idx == 0 && line == "version=1") {
                continue;
            }
            if let Some(entry) = LeaderboardEntry::decode_line(line) {
                entries.push(entry);
            }
        }
        entries.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.depth.cmp(&a.depth)));
        Self { entries }
    }
}

pub fn load_leaderboards() -> Leaderboards {
    leaderboards_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Leaderboards::default, |t| Leaderboards::decode(&t))
}

pub fn save_leaderboards(boards: &Leaderboards) {
    if let Some(path) = leaderboards_path() {
        write_atomically(&path, &boards.encode());
    }
}

/// Atomically writes a file (temp file + rename) so a crash never truncates it.
fn write_atomically(path: &Path, contents: &str) {
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, contents).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

/// What the player has set in the video menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Video {
    /// `None` is uncapped.
    pub frame_cap: Option<NonZeroU32>,
    pub pixel: bool,
    pub retro: bool,
    /// From 0.0, no screenshake, to 1.0, all of it.
    pub shake: f32,
    /// Whether holding the right stick steady expands the aim guide into a one-bounce preview.
    pub bank_preview: bool,
    pub style: ShellStyle,
    /// Share of their classic speed at which shells fly in the Up Close style.
    pub shell_speed: f32,
    /// Gunplay reloads with new shells rather than calling the spent ones back.
    pub fresh_shells: bool,
}

impl Default for Video {
    fn default() -> Self {
        Self {
            frame_cap: None,
            pixel: false,
            retro: false,
            shake: 1.0,
            bank_preview: true,
            style: ShellStyle::Classic,
            shell_speed: DEFAULT_SHELL_SPEED,
            fresh_shells: false,
        }
    }
}

/// The settings are kept apart from the run, so that neither can spoil the other.
fn settings_path() -> Option<PathBuf> {
    Some(data_dir()?.join("settings"))
}

fn encode_settings(video: &Video) -> String {
    format!(
        "frame_cap={}\npixel_mode={}\nretro={}\nscreenshake={}\nbank_preview={}\nshell_style={}\nshell_speed={}\nfresh_shells={}\n",
        video.frame_cap.map_or(0, NonZeroU32::get),
        video.pixel,
        video.retro,
        video.shake,
        video.bank_preview,
        video.style.key(),
        video.shell_speed,
        video.fresh_shells,
    )
}

/// Anything missing or unreadable keeps its default.
fn decode_settings(text: &str) -> Video {
    let mut video = Video::default();
    for (key, value) in text.lines().filter_map(|line| line.trim().split_once('=')) {
        match key {
            "frame_cap" => video.frame_cap = value.parse().ok(),
            "pixel_mode" => video.pixel = value == "true",
            "retro" => video.retro = value == "true",
            "bank_preview" => video.bank_preview = value != "false",
            "shell_style" => video.style = ShellStyle::from_key(value).unwrap_or_default(),
            "fresh_shells" => video.fresh_shells = value == "true",
            "shell_speed" => {
                if let Ok(speed) = value.parse::<f32>()
                    && speed.is_finite()
                {
                    video.shell_speed = speed.clamp(SLOWEST_SHELLS, 1.0);
                }
            }
            "screenshake" => {
                if let Ok(shake) = value.parse::<f32>()
                    && shake.is_finite()
                {
                    video.shake = shake.clamp(0.0, 1.0);
                }
            }
            _ => {}
        }
    }
    video
}

pub fn load_video() -> Video {
    settings_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map_or_else(Video::default, |text| decode_settings(&text))
}

pub fn save_video(video: &Video) {
    if let Some(path) = settings_path() {
        write_atomically(&path, &encode_settings(video));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_reject_corrupt_save() {
        let run = RunSave {
            seed: 42_001,
            region: 2,
            depth: 7,
            best_depth: 11,
            streak: 4,
            best_streak: 6,
            score: 3_450,
            best_score: 9_800,
            best_combo: 7,
            played_millis: 30_550,
            damage_taken: 2,
            petals: 2,
            shells: vec![
                "prism_shell".into(),
                "heavy_slug".into(),
                "tether_shell".into(),
            ],
            mods: vec!["wide_catch".into()],
            equipped: vec!["heavy_slug".into(), "arc_shell".into()],
            risky: true,
            next_replace: 2,
            seen_wardens: vec!["bastion_crab".into()],
            last_warden: Some("bastion_crab".into()),
        };
        let encoded = run.encode();
        assert_eq!(RunSave::decode(&encoded), Some(run));
        let older = RunSave::decode("version=1\nshells=prism_shell\n").expect("still loads");
        assert!(older.equipped.is_empty());
        assert_eq!(older.played_millis, 0);
        assert_eq!(older.damage_taken, 0);
        assert!(!older.risky);
        assert_eq!(RunSave::decode("garbage"), None);
        assert_eq!(RunSave::decode("version=99\nseed=1\n"), None);
    }

    #[test]
    fn video_settings_survive_a_round_trip_and_bad_text_keeps_the_defaults() {
        for video in [
            Video::default(),
            Video {
                frame_cap: NonZeroU32::new(237),
                pixel: true,
                retro: false,
                shake: 0.45,
                bank_preview: false,
                style: ShellStyle::Gunplay,
                shell_speed: 0.4,
                fresh_shells: true,
            },
            Video {
                frame_cap: NonZeroU32::new(1),
                pixel: false,
                retro: true,
                shake: 0.0,
                bank_preview: true,
                style: ShellStyle::UpClose,
                shell_speed: 1.0,
                fresh_shells: false,
            },
        ] {
            assert_eq!(decode_settings(&encode_settings(&video)), video);
        }
        assert_eq!(decode_settings(""), Video::default());
        assert_eq!(
            decode_settings(
                "frame_cap=fast\nscreenshake=NaN\nshell_style=odd\nshell_speed=NaN\nnonsense\n"
            ),
            Video::default()
        );
        // A file from before there was more than the cap.
        assert_eq!(
            decode_settings("frame_cap=120\n").frame_cap,
            NonZeroU32::new(120)
        );
    }

    #[test]
    fn older_profile_keeps_chambers_without_inventing_run_starts() {
        use crate::achievements::{Stat, backfill};

        let mut profile = ProfileData::decode("version=1\nstats=chambers:166\n").unwrap();
        backfill(&mut profile);
        assert!(profile.has_legacy_stats);
        assert_eq!(profile.stat(Stat::Chambers), 166);
        assert_eq!(profile.stat(Stat::RunsStarted), 0);
        assert_eq!(ProfileData::decode(&profile.encode()), Some(profile));
    }

    #[test]
    fn profile_and_index_round_trip_and_sanitize_nickname() {
        assert_eq!(sanitize_nickname("  A!  "), "Skater");
        assert_eq!(sanitize_nickname("Prism=Runner|X"), "PrismRunnerX");
        assert_eq!(
            sanitize_nickname("ThisNicknameIsFarTooLongToFit"),
            "ThisNicknameIsFa"
        );

        let mut p = ProfileData::new("p7", "Sun Walker", 2);
        p.finish = ProfileFinish::Gold;
        p.outfit = crate::wardrobe::Outfit::decode("Sun Hat,Guard Plates,Long Blades");
        p.achievements.insert("triple_skewer".into());
        p.hub_repairs.insert("fountain".into());
        p.best_depth = 14;
        p.best_score = 12_340;
        p.best_combo = 19;
        p.wardens_defeated = 3;
        p.stats.insert("kills".into(), 412);
        p.stats.insert("seal_PK".into(), 2);
        p.shells_seen.insert("arc_shell".into());
        assert_eq!(ProfileData::decode(&p.encode()), Some(p));

        let idx = ProfilesIndex {
            active: "p7".into(),
            ids: vec!["p1".into(), "p7".into()],
        };
        assert_eq!(ProfilesIndex::decode(&idx.encode()), Some(idx));
        assert_eq!(ProfilesIndex::decode("garbage"), None);
    }

    #[test]
    fn leaderboards_sort_filter_and_round_trip() {
        let mut boards = Leaderboards::default();
        boards.record(LeaderboardEntry {
            mode: "endless".into(),
            challenge: "standard".into(),
            profile_id: "p1".into(),
            profile_key: String::new(),
            nickname: "One".into(),
            score: 1_500,
            depth: 4,
            best_combo: 6,
            duration_secs: 95,
            seed: 10,
            shells: vec!["kinetic_standard".into()],
        });
        boards.record(LeaderboardEntry {
            mode: "endless".into(),
            challenge: "standard".into(),
            profile_id: "p2".into(),
            profile_key: String::new(),
            nickname: "Two".into(),
            score: 4_200,
            depth: 9,
            best_combo: 15,
            duration_secs: 210,
            seed: 20,
            shells: vec!["prism_shell".into(), "tether_shell".into()],
        });
        let decoded = Leaderboards::decode(&boards.encode());
        let top = decoded.top("endless", None, 10);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].nickname, "Two");
        assert_eq!(top[1].nickname, "One");
        let one_day = decoded.top("endless", Some(10), 10);
        assert_eq!(one_day.len(), 1);
        assert_eq!(one_day[0].nickname, "One");

        // Runs with challenges share the board, and one player holds three lines at most.
        for score in [5_000, 6_000, 7_000, 8_000] {
            boards.record(LeaderboardEntry {
                challenge: "GP".into(),
                score,
                ..boards.entries[0].clone()
            });
        }
        let top: Vec<u64> = boards
            .top("endless", None, 10)
            .iter()
            .map(|e| e.score)
            .collect();
        assert_eq!(top, [8_000, 7_000, 6_000, 1_500]);
    }
}
