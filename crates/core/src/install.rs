//! Adds or removes our hook in Claude's settings without touching anything else.

use crate::language::tr;
use serde_json::{Value, json};
use std::io;
use std::path::{Path, PathBuf};

/// The user may take hours to answer. The hook must not time out before that.
const TIMEOUT_SECONDS: u64 = 24 * 60 * 60;
/// Start of the file name, so that a download such as `agent-status (1).exe` counts too.
const EXE_NAME: &str = "agent-status";

fn is_ours(hook: &Value) -> bool {
    let command = hook["command"].as_str().unwrap_or_default();
    Path::new(command).file_stem().is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().starts_with(EXE_NAME))
        && hook["args"] == json!(["hook"])
}

/// Returns the settings with our hook set to `exe`, or removed if `exe` is None.
pub fn merge(mut settings: Value, exe: Option<&str>) -> io::Result<Value> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, format!("settings.json: {what}"));
    let root = settings.as_object_mut().ok_or_else(|| invalid(tr("kein JSON-Objekt", "not a JSON object")))?;
    if exe.is_none() && !root.contains_key("hooks") {
        return Ok(settings);
    }
    let hooks = root.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks.as_object_mut().ok_or_else(|| invalid(tr("\"hooks\" ist kein Objekt", "\"hooks\" is not an object")))?;
    let groups = hooks.entry("PermissionRequest").or_insert_with(|| json!([]));
    let groups = groups.as_array_mut().ok_or_else(|| invalid(tr("\"PermissionRequest\" ist keine Liste", "\"PermissionRequest\" is not a list")))?;
    groups.retain_mut(|group| match group["hooks"].as_array_mut() {
        Some(list) => {
            let before = list.len();
            list.retain(|hook| !is_ours(hook));
            before == list.len() || !list.is_empty()
        }
        None => true,
    });
    if let Some(exe) = exe {
        groups.push(json!({"hooks": [
            {"type": "command", "command": exe, "args": ["hook"], "timeout": TIMEOUT_SECONDS}
        ]}));
    }
    if groups.is_empty() {
        hooks.shift_remove("PermissionRequest");
    }
    if hooks.is_empty() {
        root.shift_remove("hooks");
    }
    Ok(settings)
}

/// Rewrites the file. Returns the backup path, or None if nothing changed.
pub fn apply(path: &Path, exe: Option<&str>) -> io::Result<Option<PathBuf>> {
    let old = match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let current: Value = match &old {
        Some(bytes) => serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))?,
        None => json!({}),
    };
    let next = merge(current.clone(), exe)?;
    if next == current {
        return Ok(None);
    }
    let backup = path.with_file_name(format!("settings.json.agent-status-{}.bak", crate::now_ms()));
    if let Some(bytes) = &old {
        std::fs::write(&backup, bytes)?;
    }
    let temp = path.with_file_name("settings.json.agent-status.tmp");
    std::fs::write(&temp, serde_json::to_string_pretty(&next)? + "\n")?;
    std::fs::rename(&temp, path)?;
    Ok(Some(backup))
}
