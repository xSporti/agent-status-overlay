use crate::language::Language;
use crate::snapshot::Keep;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Windows display number, as in `\\.\DISPLAY2`.
    pub display: u32,
    /// Window offset from the right and top edge of that monitor, in physical pixels.
    pub right: i32,
    pub top: i32,
    /// How long a finished session keeps its full card.
    pub finished_minutes: u64,
    /// How long it is listed as done after that.
    pub done_hours: u64,
    /// How long finished sessions and their questions keep their color.
    pub highlight_minutes: u64,
    /// How often the plan limits are fetched while sessions are active. 0 turns it off.
    pub usage_minutes: u64,
    /// Quiet sounds when a session needs the user or is finished.
    pub sound: bool,
    /// Chosen in the tray. None follows Windows.
    pub language: Option<Language>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            display: 2,
            right: 16,
            top: 16,
            finished_minutes: 10,
            done_hours: 24,
            highlight_minutes: 30,
            usage_minutes: 5,
            sound: true,
            language: None,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("agent-status").join("config.json")
    }

    pub fn keep(&self) -> Keep {
        Keep {
            finished_ms: self.finished_minutes * 60_000,
            done_ms: self.done_hours * 3_600_000,
            highlight_ms: self.highlight_minutes * 60_000,
        }
    }

    pub fn load() -> Self {
        std::fs::read(Self::path()).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path();
        std::fs::create_dir_all(path.parent().expect("config path has a parent"))?;
        std::fs::write(path, serde_json::to_vec_pretty(self)?)
    }
}
