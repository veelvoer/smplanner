//! Settings, kept as JSON next to the snapshot the watch reads.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// the schedule feed (ICS / webcal link)
    pub feed_url: String,
    /// optional second feed with absent teachers
    pub absence_url: String,
    /// let the watch fetch the planner over Bluetooth
    pub watch_bridge: bool,
    /// "auto" (Material You), "light", "dark"
    pub theme: String,
    /// local-naive seconds of the last good sync
    pub last_sync: i64,
}

pub struct Store {
    pub s: Settings,
    dir: PathBuf,
}

impl Store {
    pub fn load(dir: PathBuf) -> Self {
        let s = std::fs::read_to_string(dir.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { s, dir }
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(t) = serde_json::to_string_pretty(&self.s) {
            let _ = std::fs::write(self.dir.join("settings.json"), t);
        }
    }

    pub fn snapshot_path(&self) -> PathBuf {
        self.dir.join("snapshot.json")
    }
}
