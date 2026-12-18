//! Schema and loader for the `.ron` files under `assets/content/`.
//!
//! Every file holds one definition. New files are picked up automatically.
//! Cross-reference, colour and weight validation arrives in Phase 2.

mod schema;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

pub use schema::*;

/// All definitions, each list ordered by file name.
#[derive(Debug, Default)]
pub struct Content {
    pub regions: Vec<RegionDefinition>,
    pub shapes: Vec<ShapeDefinition>,
    pub stamps: Vec<StampDefinition>,
    pub shells: Vec<ShellDefinition>,
    pub mods: Vec<ModDefinition>,
    pub hazards: Vec<HazardDefinition>,
    pub enemies: Vec<EnemyDefinition>,
    pub wardens: Vec<WardenDefinition>,
}

#[derive(Debug)]
pub struct ContentError {
    pub path: PathBuf,
    pub message: String,
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

impl std::error::Error for ContentError {}

impl Content {
    /// Loads every category from `root` (normally `assets/content`).
    pub fn load(root: &Path) -> Result<Self, ContentError> {
        Ok(Self {
            regions: load_dir(&root.join("regions"))?,
            shapes: load_dir(&root.join("shapes"))?,
            stamps: load_dir(&root.join("stamps"))?,
            shells: load_dir(&root.join("shells"))?,
            mods: load_dir(&root.join("mods"))?,
            hazards: load_dir(&root.join("hazards"))?,
            enemies: load_dir(&root.join("enemies"))?,
            wardens: load_dir(&root.join("wardens"))?,
        })
    }
}

fn load_dir<T: DeserializeOwned>(dir: &Path) -> Result<Vec<T>, ContentError> {
    let fail = |path: &Path, message: String| ContentError {
        path: path.to_owned(),
        message,
    };
    let mut paths = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| fail(dir, e.to_string()))? {
        let path = entry.map_err(|e| fail(dir, e.to_string()))?.path();
        if path.extension().is_some_and(|ext| ext == "ron") {
            paths.push(path);
        }
    }
    paths.sort();
    paths
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|e| fail(path, e.to_string()))?;
            ron::from_str(&text).map_err(|e| fail(path, e.to_string()))
        })
        .collect()
}
