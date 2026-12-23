//! Reads `~/.claude/sessions/<pid>.json`. The format is undocumented, so every
//! field except pid and session id is optional.

use serde::Deserialize;
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    pub name: Option<String>,
    /// `derived` names are made from the folder and say nothing about the task.
    pub name_source: Option<String>,
    pub entrypoint: Option<String>,
    pub status: Option<String>,
    pub waiting_for: Option<String>,
    pub started_at: u64,
    pub status_updated_at: u64,
    pub prompted_at: Option<u64>,
    pub proc_start: Option<String>,
}

pub fn read(claude_dir: &Path) -> Vec<Session> {
    let Ok(entries) = std::fs::read_dir(claude_dir.join("sessions")) else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| serde_json::from_slice::<Session>(&std::fs::read(path).ok()?).ok())
        .filter(|session| session.pid != 0 && !session.session_id.is_empty())
        .collect()
}

/// True if the process runs and is the one that wrote the entry, not a reused pid.
pub fn is_alive(session: &Session) -> bool {
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: the handle is checked, used only with valid out-pointers, and closed once.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, session.pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let running = GetExitCodeProcess(handle, &mut code) != 0 && code == STILL_ACTIVE;
        let mut times = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let [created, exited, kernel, user] = &mut times;
        let timed = GetProcessTimes(handle, created, exited, kernel, user) != 0;
        let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        CloseHandle(handle);
        let same = match session.proc_start.as_deref().and_then(|start| start.parse::<u64>().ok()) {
            Some(recorded) if timed => recorded == created,
            _ => true,
        };
        running && same
    }
}
