//! Plan limits as Claude Code last saw them, and a way to have it look again.
//!
//! Claude Code keeps the answer of its usage endpoint in `.claude.json`. That is undocumented,
//! so everything here is optional. We never touch the login: `claude -p /usage` fetches the
//! numbers itself, without a model request.

use crate::config::Config;
use serde_json::Value;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Where Claude Code compacts a chat by default, as `/context` reports it. The models
/// themselves could hold more.
const CONTEXT_TOKENS: u64 = 400_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub percent: f32,
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Usage {
    pub fetched_at: u64,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
}

/// `.claude.json` lies beside `.claude`, but inside a directory set by `CLAUDE_CONFIG_DIR`.
fn state_file() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".claude.json")
}

pub fn read() -> Option<Usage> {
    parse(&serde_json::from_slice(&std::fs::read(state_file()).ok()?).ok()?)
}

pub fn parse(state: &Value) -> Option<Usage> {
    let cache = &state["cachedUsageUtilization"];
    let window = |name: &str| {
        let window = &cache["utilization"][name];
        Some(Window {
            percent: window["utilization"].as_f64()? as f32,
            resets_at: window["resets_at"].as_str().and_then(unix_ms),
        })
    };
    let usage = Usage {
        fetched_at: cache["fetchedAtMs"].as_u64()?,
        five_hour: window("five_hour"),
        seven_day: window("seven_day"),
    };
    (usage.five_hour.is_some() || usage.seven_day.is_some()).then_some(usage)
}

/// Milliseconds since 1970 for a time such as `2026-12-23T19:10:00+00:00`.
pub(crate) fn unix_ms(time: &str) -> Option<u64> {
    let number = |from: usize, to: usize| time.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    // Days of the civil calendar, with years that start in March.
    let shifted = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = shifted * 365 + shifted / 4 - shifted / 100 + shifted / 400 + day_of_year - 719_468;
    let mut seconds = days * 86_400 + number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    let zone = time.len().checked_sub(6).filter(|at| *at >= 19 && matches!(time.as_bytes()[*at], b'+' | b'-'));
    if let Some(at) = zone {
        let offset = number(at + 1, at + 3)? * 3600 + number(at + 4, at + 6)? * 60;
        seconds -= if time.as_bytes()[at] == b'-' { -offset } else { offset };
    }
    u64::try_from(seconds * 1000).ok()
}

/// Tokens after which Claude compacts a chat with this model.
pub fn context_window(settings: &Value, model: &str) -> u64 {
    settings["modelSettings"][model]["autoCompactWindow"].as_u64().filter(|size| *size > 0).unwrap_or(CONTEXT_TOKENS)
}

/// Where our own calls run. Sessions in this folder are not shown.
pub fn own_dir() -> PathBuf {
    Config::path().parent().map(Path::to_owned).unwrap_or_default()
}

#[derive(Default)]
pub struct Refresher {
    tried_at: u64,
    running: Arc<AtomicBool>,
    /// Set if a call reached a model. That would eat the very limits we watch.
    off: Arc<AtomicBool>,
}

impl Refresher {
    /// Asks Claude Code for new numbers in the background, if the known ones are too old.
    pub fn tick(&mut self, known: Option<&Usage>, now: u64, interval_ms: u64, done: impl FnOnce() + Send + 'static) {
        let last = self.tried_at.max(known.map_or(0, |usage| usage.fetched_at));
        if interval_ms == 0 || now.saturating_sub(last) < interval_ms || self.off.load(Ordering::Relaxed) {
            return;
        }
        if self.running.swap(true, Ordering::Relaxed) {
            return;
        }
        self.tried_at = now;
        let (running, off) = (self.running.clone(), self.off.clone());
        std::thread::spawn(move || {
            if ask_claude().is_some_and(|answer| !was_free(&answer)) {
                off.store(true, Ordering::Relaxed);
            }
            running.store(false, Ordering::Relaxed);
            done();
        });
    }
}

/// True if the command was handled without a model request.
pub fn was_free(answer: &str) -> bool {
    serde_json::from_str::<Value>(answer).is_ok_and(|answer| answer["num_turns"] == 0)
}

fn ask_claude() -> Option<String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let dir = own_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let mut child = Command::new(find_claude()?)
        // Haiku only matters if a future version should take "/usage" for a prompt.
        .args(["-p", "/usage", "--model", "haiku", "--safe-mode", "--no-session-persistence", "--output-format", "json"])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout.read_to_string(&mut text).map(|_| text)
    });
    let started = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if started.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    reader.join().ok()?.ok().filter(|text| !text.is_empty())
}

/// The CLI from PATH or npm, else the one inside the newest VS Code extension.
fn find_claude() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let npm = r"node_modules\@anthropic-ai\claude-code\bin\claude.exe";
    // Empty or relative entries would run a claude.exe from whatever folder we were started in.
    let folders = std::env::split_paths(&path).filter(|dir| dir.is_absolute());
    let mut known = folders.flat_map(|dir| [dir.join("claude.exe"), dir.join(npm)]);
    known.find(|file| file.is_file()).or_else(|| {
        let extensions = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".vscode\extensions");
        std::fs::read_dir(extensions)
            .ok()?
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("anthropic.claude-code-"))
            .map(|entry| entry.path().join(r"resources\native-binary\claude.exe"))
            .filter(|file| file.is_file())
            .max_by_key(|file| file.metadata().and_then(|meta| meta.modified()).ok())
    })
}
