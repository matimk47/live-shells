//! Zero-dependency auto-save and resume (`live-shells/run.save` in the platform's data folder),
//! and the settings that outlive runs (`settings` beside it).

use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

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
    pub petals: u8,
    pub shells: Vec<String>,
    pub mods: Vec<String>,
    /// Every shell equipped during the run. Saves from before this have none.
    pub equipped: Vec<String>,
    /// The clearing was entered through a Risk door.
    pub risky: bool,
    /// The clip slot the next reward replaces once there is no new one.
    pub next_replace: usize,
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
        out.push_str(&format!("petals={}\n", self.petals));
        out.push_str(&format!("shells={}\n", self.shells.join(",")));
        out.push_str(&format!("mods={}\n", self.mods.join(",")));
        out.push_str(&format!("equipped={}\n", self.equipped.join(",")));
        out.push_str(&format!("risky={}\n", self.risky));
        out.push_str(&format!("next_replace={}\n", self.next_replace));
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
        let mut petals = 3u8;
        let mut shells = Vec::new();
        let mut mods = Vec::new();
        let mut equipped = Vec::new();
        let mut risky = false;
        let mut next_replace = 0usize;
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
                "petals" => petals = val.trim().parse::<u8>().ok()?.clamp(1, 3),
                "shells" => shells = list(val),
                "mods" => mods = list(val),
                "equipped" => equipped = list(val),
                "risky" => risky = val.trim().parse().ok()?,
                "next_replace" => next_replace = val.trim().parse().ok()?,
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
            petals,
            shells,
            mods,
            equipped,
            risky,
            next_replace,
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

/// Where the run is saved.
pub fn save_path() -> Option<PathBuf> {
    Some(data_dir()?.join("run.save"))
}

pub fn load() -> Option<RunSave> {
    let text = std::fs::read_to_string(save_path()?).ok()?;
    RunSave::decode(&text)
}

pub fn save(run: &RunSave) {
    if let Some(path) = save_path() {
        write_atomically(&path, &run.encode());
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
}

impl Default for Video {
    fn default() -> Self {
        Self {
            frame_cap: None,
            pixel: false,
            retro: false,
            shake: 1.0,
        }
    }
}

/// The settings are kept apart from the run, so that neither can spoil the other.
fn settings_path() -> Option<PathBuf> {
    Some(data_dir()?.join("settings"))
}

fn encode_settings(video: &Video) -> String {
    format!(
        "frame_cap={}\npixel_mode={}\nretro={}\nscreenshake={}\n",
        video.frame_cap.map_or(0, NonZeroU32::get),
        video.pixel,
        video.retro,
        video.shake,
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
        };
        let encoded = run.encode();
        assert_eq!(RunSave::decode(&encoded), Some(run));
        let older = RunSave::decode("version=1\nshells=prism_shell\n").expect("still loads");
        assert!(older.equipped.is_empty());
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
            },
            Video {
                frame_cap: NonZeroU32::new(1),
                pixel: false,
                retro: true,
                shake: 0.0,
            },
        ] {
            assert_eq!(decode_settings(&encode_settings(&video)), video);
        }
        assert_eq!(decode_settings(""), Video::default());
        assert_eq!(
            decode_settings("frame_cap=fast\nscreenshake=NaN\nnonsense\n"),
            Video::default()
        );
        // A file from before there was more than the cap.
        assert_eq!(
            decode_settings("frame_cap=120\n").frame_cap,
            NonZeroU32::new(120)
        );
    }
}
