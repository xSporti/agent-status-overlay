//! Reads what a session is doing from the end of its transcript.

use crate::one_line;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const TAIL_BYTES: u64 = 256 * 1024;
/// A subagent without a finish mark and without writes for this long counts as gone.
const SUBAGENT_STALE_MS: u64 = 10 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Activity {
    pub prompt: Option<String>,
    /// Latest assistant step: a tool call or a text.
    pub step: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Subagent {
    pub id: String,
    pub kind: String,
    pub description: String,
    pub step: Option<String>,
}

#[derive(Default)]
pub struct Reader {
    paths: HashMap<String, PathBuf>,
    cache: HashMap<PathBuf, (u64, u64, Activity)>,
}

impl Reader {
    pub fn activity(&mut self, claude_dir: &Path, session_id: &str) -> Activity {
        match self.locate(claude_dir, session_id) {
            Some(path) => self.cached(&path),
            None => Activity::default(),
        }
    }

    pub fn running_subagents(&mut self, claude_dir: &Path, session_id: &str, now: u64) -> Vec<Subagent> {
        let Some(path) = self.locate(claude_dir, session_id) else { return Vec::new() };
        let Ok(entries) = std::fs::read_dir(path.with_extension("").join("subagents")) else { return Vec::new() };
        let mut found = Vec::new();
        for meta_path in entries.flatten().map(|entry| entry.path()) {
            let Some(name) = meta_path.file_name().and_then(|name| name.to_str()) else { continue };
            let Some(id) = name.strip_suffix(".meta.json") else { continue };
            let log = meta_path.with_file_name(format!("{id}.jsonl"));
            let fresh = stamp(&log).is_some_and(|(modified, _)| now.saturating_sub(modified) < SUBAGENT_STALE_MS);
            if !fresh {
                continue;
            }
            let meta: Value = std::fs::read(&meta_path)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            if meta["finished"] == true {
                continue;
            }
            found.push(Subagent {
                id: id.to_owned(),
                kind: meta["agentType"].as_str().unwrap_or("agent").to_owned(),
                description: meta["description"].as_str().unwrap_or_default().to_owned(),
                step: self.cached(&log).step,
            });
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    fn locate(&mut self, claude_dir: &Path, session_id: &str) -> Option<PathBuf> {
        if let Some(path) = self.paths.get(session_id) {
            return Some(path.clone());
        }
        let file = format!("{session_id}.jsonl");
        let path = std::fs::read_dir(claude_dir.join("projects"))
            .ok()?
            .flatten()
            .map(|project| project.path().join(&file))
            .find(|path| path.is_file())?;
        self.paths.insert(session_id.to_owned(), path.clone());
        Some(path)
    }

    fn cached(&mut self, path: &Path) -> Activity {
        let Some((modified, len)) = stamp(path) else { return Activity::default() };
        if let Some((m, l, activity)) = self.cache.get(path)
            && (*m, *l) == (modified, len)
        {
            return activity.clone();
        }
        let mut activity = read_tail(path).map(|tail| parse(&tail)).unwrap_or_default();
        // The prompt of a long turn can lie before the tail.
        if activity.prompt.is_none() {
            activity.prompt = self.cache.get(path).and_then(|(_, _, old)| old.prompt.clone());
        }
        self.cache.insert(path.to_owned(), (modified, len, activity.clone()));
        activity
    }
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = path.metadata().ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((modified.as_millis() as u64, meta.len()))
}

fn read_tail(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn parse(tail: &str) -> Activity {
    let mut activity = Activity::default();
    // Cut-off first lines and half-written last lines fail to parse and are skipped.
    for row in tail.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let content = &row["message"]["content"];
        match row["type"].as_str() {
            Some("assistant") if activity.step.is_none() => {
                activity.step = content.as_array().and_then(|blocks| blocks.iter().rev().find_map(step));
            }
            Some("user") if activity.prompt.is_none() && row["isMeta"] != true => {
                activity.prompt = prompt(content);
            }
            Some("last-prompt") if activity.prompt.is_none() => {
                activity.prompt = prompt(&row["lastPrompt"]);
            }
            _ => {}
        }
        if activity.step.is_some() && activity.prompt.is_some() {
            break;
        }
    }
    activity
}

fn step(block: &Value) -> Option<String> {
    match block["type"].as_str()? {
        "tool_use" => Some(tool_summary(block["name"].as_str()?, &block["input"])),
        "text" => Some(one_line(block["text"].as_str()?, 160)).filter(|text| !text.is_empty()),
        _ => None,
    }
}

fn prompt(content: &Value) -> Option<String> {
    let usable = |text: &str| {
        let text = text.trim();
        (!text.is_empty() && !text.starts_with('<') && !text.starts_with("[Request interrupted"))
            .then(|| one_line(text, 160))
    };
    match content {
        Value::String(text) => usable(text),
        Value::Array(blocks) => blocks.iter().rev().find_map(|block| usable(block["text"].as_str()?)),
        _ => None,
    }
}

/// One line such as `Bash: cargo test`.
pub fn tool_summary(name: &str, input: &Value) -> String {
    const KEYS: [&str; 9] =
        ["command", "file_path", "notebook_path", "pattern", "url", "query", "description", "skill", "prompt"];
    match KEYS.iter().find_map(|key| input[*key].as_str()) {
        Some(detail) => format!("{name}: {}", one_line(detail, 140)),
        None => name.to_owned(),
    }
}
