//! Reads what a session is doing from the end of its transcript.

use crate::language::tr;
use crate::one_line;
use crate::usage::unix_ms;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const TAIL_BYTES: u64 = 1024 * 1024;
/// A subagent without a finish mark and without writes for this long counts as gone.
const SUBAGENT_STALE_MS: u64 = 10 * 60 * 1000;
/// How many steps of a turn are kept.
const MAX_STEPS: usize = 8;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Activity {
    pub prompt: Option<String>,
    /// What Claude said last in this turn, shortened to its first paragraph.
    pub text: Option<String>,
    /// The question that text ends with.
    pub question: Option<String>,
    /// The tool call after that text.
    pub action: Option<String>,
    pub context: Option<Context>,
    /// The latest steps of this turn, newest first.
    pub steps: Vec<Step>,
    pub prompted_at: Option<u64>,
}

/// One thing Claude did or said.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub at_ms: Option<u64>,
    /// Said to the user, not a tool call.
    pub said: bool,
    pub text: String,
}

/// How full the chat is, taken from the latest model answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Context {
    pub tokens: u64,
    pub model: String,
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
                step: Some(self.cached(&log)).and_then(|activity| activity.action.or(activity.text)),
            });
        }
        found.sort_by(|a, b| a.id.cmp(&b.id));
        found
    }

    /// Has every transcript read again. The old results stay as fallback, see `cached`.
    pub fn expire(&mut self) {
        for (modified, len, _) in self.cache.values_mut() {
            (*modified, *len) = (0, u64::MAX);
        }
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
        if activity.prompt.is_none()
            && let Some((_, _, old)) = self.cache.get(path)
        {
            activity.prompt = old.prompt.clone();
            activity.prompted_at = old.prompted_at;
            if activity.text.is_none() {
                activity.text = old.text.clone();
            }
        }
        if activity.context.is_none() {
            activity.context = self.cache.get(path).and_then(|(_, _, old)| old.context.clone());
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

fn context(tail: &str) -> Option<Context> {
    let rows = tail.lines().rev().filter(|line| line.contains(r#""type":"assistant""#));
    rows.filter_map(|line| serde_json::from_str::<Value>(line).ok()).find_map(|row| {
        let usage = &row["message"]["usage"];
        let count = |key: &str| usage[key].as_u64().unwrap_or(0);
        let tokens = count("input_tokens") + count("cache_creation_input_tokens") + count("cache_read_input_tokens");
        // Error messages are written as answers without tokens.
        let real = row["type"] == "assistant" && row["isSidechain"] != true && tokens > 0;
        real.then(|| Context { tokens, model: row["message"]["model"].as_str().unwrap_or_default().to_owned() })
    })
}

pub fn parse(tail: &str) -> Activity {
    let mut activity = Activity { context: context(tail), ..Activity::default() };
    // Cut-off first lines and half-written last lines fail to parse and are skipped.
    let rows = tail.lines().rev().filter(|line| line.contains(r#""type":"assistant""#) || line.contains(r#""type":"user""#) || line.contains(r#""type":"last-prompt""#));
    for row in rows.filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let content = &row["message"]["content"];
        let at_ms = row["timestamp"].as_str().and_then(unix_ms);
        match row["type"].as_str() {
            Some("assistant") if activity.text.is_none() || activity.steps.len() < MAX_STEPS => {
                for block in content.as_array().into_iter().flatten().rev() {
                    let text = block["text"].as_str().unwrap_or_default();
                    let step = match block["type"].as_str() {
                        Some("tool_use") => block["name"].as_str().map(|name| tool_action(name, &block["input"])),
                        Some("text") => opening(text),
                        _ => None,
                    };
                    if let Some(step) = step {
                        add_step(&mut activity.steps, Step { at_ms, said: block["type"] == "text", text: step });
                    }
                    if block["type"] == "tool_use" && activity.action.is_none() && activity.text.is_none() {
                        activity.action = block["name"].as_str().map(|name| tool_action(name, &block["input"]));
                    } else if block["type"] == "text" && activity.text.is_none() {
                        activity.text = opening(text);
                        activity.question = closing_question(text);
                    }
                }
            }
            Some("user") if row["isMeta"] != true => {
                // Everything before the prompt belongs to earlier turns.
                if let Some(text) = prompt(content) {
                    activity.prompt = Some(text);
                    activity.prompted_at = at_ms;
                    break;
                }
                if activity.text.is_none() && activity.action.is_none() && is_interruption(content) {
                    let text = tr("Von dir abgebrochen.", "Stopped by you.").to_owned();
                    activity.steps.push(Step { at_ms, said: true, text: text.clone() });
                    activity.text = Some(text);
                }
            }
            Some("last-prompt") if activity.prompt.is_none() => activity.prompt = prompt(&row["lastPrompt"]),
            _ => {}
        }
    }
    activity
}

/// Repeating the same step, such as reading a file in parts, counts once.
fn add_step(steps: &mut Vec<Step>, step: Step) {
    if steps.len() < MAX_STEPS && steps.last().is_none_or(|newer| newer.text != step.text) {
        steps.push(step);
    }
}

fn is_interruption(content: &Value) -> bool {
    let marked = |text: &Value| text.as_str().is_some_and(|text| text.starts_with("[Request interrupted"));
    marked(content) || content.as_array().is_some_and(|blocks| blocks.iter().any(|block| marked(&block["text"])))
}

/// The first paragraph that says something, without Markdown.
fn opening(text: &str) -> Option<String> {
    text.split("\n\n")
        .map(str::trim)
        .filter(|part| !part.starts_with(['#', '|']) && !part.starts_with("```"))
        .map(|part| one_line(&plain(part), 300))
        .find(|part| !part.is_empty())
}

/// The last line, if it asks something.
fn closing_question(text: &str) -> Option<String> {
    let line = plain(text.trim().lines().last()?);
    let line = line.trim();
    if !line.ends_with('?') {
        return None;
    }
    // Of a long line only the last sentence, so that the question itself is never cut off.
    let start = if line.chars().count() > 240 { line.rfind(". ").map_or(0, |at| at + 2) } else { 0 };
    Some(one_line(&line[start..], 300))
}

/// Drops the Markdown that shows up in chat answers: emphasis, code marks, list marks, link targets.
fn plain(text: &str) -> String {
    let lines: Vec<&str> =
        text.lines().map(|line| line.trim_start().trim_start_matches(['#', '>']).trim_start()).collect();
    let text = lines.iter().map(|line| line.strip_prefix("- ").unwrap_or(line)).collect::<Vec<_>>().join("\n");
    let mut rest = text.replace("**", "").replace('`', "");
    let mut result = String::new();
    while let Some(middle) = rest.find("](") {
        let (Some(open), Some(close)) = (rest[..middle].rfind('['), rest[middle..].find(')')) else { break };
        result.push_str(&rest[..open]);
        result.push_str(&rest[open + 1..middle]);
        rest = rest[middle + close + 1..].to_owned();
    }
    result + &rest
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

/// Says in words what a tool call does, such as `Reading theme.rs`.
pub fn tool_action(name: &str, input: &Value) -> String {
    let text = |key: &str| input[key].as_str().map(|text| one_line(text, 140)).filter(|text| !text.is_empty());
    let file = |key: &str| text(key).map(|path| path.rsplit(['/', '\\']).next().unwrap_or_default().to_owned());
    let sentence = |verb: &str, object: Option<String>| object.map(|object| format!("{verb} {object}"));
    let known = match name {
        "Bash" | "PowerShell" => text("description").or_else(|| sentence(tr("Führt aus:", "Running:"), text("command"))),
        "Read" => sentence(tr("Liest", "Reading"), file("file_path")),
        "Edit" | "MultiEdit" => sentence(tr("Bearbeitet", "Editing"), file("file_path")),
        "Write" => sentence(tr("Schreibt", "Writing"), file("file_path")),
        "NotebookEdit" => sentence(tr("Bearbeitet", "Editing"), file("notebook_path")),
        "Grep" | "Glob" => sentence(tr("Sucht nach", "Searching for"), text("pattern")),
        "WebSearch" => sentence(tr("Sucht im Web:", "Searching the web:"), text("query")),
        "WebFetch" => sentence(tr("Liest", "Reading"), text("url")),
        "Agent" | "Task" => sentence(tr("Startet Agent:", "Starting agent:"), text("description")),
        "Skill" => sentence(tr("Nutzt Skill", "Using skill"), text("skill")),
        "AskUserQuestion" => Some(tr("Stellt dir eine Frage", "Asking you a question").into()),
        "ExitPlanMode" => Some(tr("Legt dir einen Plan vor", "Showing you a plan").into()),
        _ => name
            .strip_prefix("mcp__")
            .and_then(|rest| rest.split_once("__"))
            .map(|(server, tool)| format!("{} {server}: {tool}", tr("Nutzt", "Using"))),
    };
    known.unwrap_or_else(|| tool_summary(name, input))
}
