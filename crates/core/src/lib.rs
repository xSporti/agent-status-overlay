pub mod broker;
pub mod chime;
pub mod config;
pub mod history;
pub mod icon;
pub mod install;
pub mod language;
mod owner;
pub mod protocol;
pub mod registry;
pub mod shortcut;
pub mod snapshot;
pub mod transcript;
pub mod usage;

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Claude's config directory. Honors `CLAUDE_CONFIG_DIR` like Claude Code does.
pub fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".claude")
    })
}

/// Shortens to `max` characters on one line.
pub fn one_line(text: &str, max: usize) -> String {
    let mut words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() > max {
        words = words.chars().take(max.saturating_sub(1)).collect::<String>() + "…";
    }
    words
}
