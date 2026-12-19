//! Zero-dependency XDG auto-save and resume (`$XDG_DATA_HOME/live-shells/run.save`).

use std::path::PathBuf;

/// Persistent run state saved on every clearing transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSave {
    pub seed: u64,
    pub region: usize,
    pub depth: u32,
    pub best_depth: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub petals: u8,
    pub shells: Vec<String>,
    pub mods: Vec<String>,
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
        out.push_str(&format!("petals={}\n", self.petals));
        out.push_str(&format!("shells={}\n", self.shells.join(",")));
        out.push_str(&format!("mods={}\n", self.mods.join(",")));
        out
    }

    pub fn decode(text: &str) -> Option<Self> {
        let mut seed = 1u64;
        let mut region = 0usize;
        let mut depth = 0u32;
        let mut best_depth = 0u32;
        let mut streak = 0u32;
        let mut best_streak = 0u32;
        let mut petals = 3u8;
        let mut shells = Vec::new();
        let mut mods = Vec::new();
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
                "petals" => petals = val.trim().parse::<u8>().ok()?.clamp(1, 3),
                "shells" => {
                    shells = val
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .collect();
                }
                "mods" => {
                    mods = val
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .collect();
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
            petals,
            shells,
            mods,
        })
    }
}

/// Resolves `$XDG_DATA_HOME/live-shells/run.save` or `~/.local/share/live-shells/run.save`.
pub fn save_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(dir).join("live-shells").join("run.save"));
    }
    let home = std::env::var_os("HOME").filter(|s| !s.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("live-shells")
            .join("run.save"),
    )
}

pub fn load() -> Option<RunSave> {
    let path = save_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    RunSave::decode(&text)
}

/// Atomically writes `save` (temp file + rename) so a crash never truncates the file.
pub fn save(run: &RunSave) {
    let Some(path) = save_path() else {
        return;
    };
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = path.with_extension("save.tmp");
    if std::fs::write(&tmp, run.encode()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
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
            petals: 2,
            shells: vec![
                "prism_shell".into(),
                "heavy_slug".into(),
                "tether_shell".into(),
            ],
            mods: vec!["curved_recall".into()],
        };
        let encoded = run.encode();
        assert_eq!(RunSave::decode(&encoded), Some(run));
        assert_eq!(RunSave::decode("garbage"), None);
        assert_eq!(RunSave::decode("version=99\nseed=1\n"), None);
    }
}
