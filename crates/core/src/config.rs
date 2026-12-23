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
    pub finished_minutes: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self { display: 2, right: 16, top: 16, finished_minutes: 10 }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("agent-status").join("config.json")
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
