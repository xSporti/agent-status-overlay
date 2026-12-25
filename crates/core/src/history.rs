//! Remembers finished sessions, so their result stays visible after they were closed.

use crate::transcript::{Context, Step};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub source: String,
    pub finished_at: u64,
    pub prompt: Option<String>,
    pub text: Option<String>,
    pub question: Option<String>,
    pub context: Option<Context>,
    pub steps: Vec<Step>,
    pub prompted_at: Option<u64>,
    /// Cleared by the user. Kept, because the session may still be open and idle.
    pub hidden: bool,
}

#[derive(Default)]
pub struct History {
    path: Option<PathBuf>,
    entries: Vec<Entry>,
    changed: bool,
}

impl History {
    pub fn load(path: PathBuf) -> Self {
        let entries = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { path: Some(path), entries, changed: false }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Adds or updates a session. A cleared one stays cleared until it finishes again.
    pub fn record(&mut self, mut entry: Entry) {
        match self.entries.iter_mut().find(|known| known.session_id == entry.session_id) {
            Some(known) => {
                entry.hidden = known.hidden && known.finished_at == entry.finished_at;
                if *known != entry {
                    *known = entry;
                    self.changed = true;
                }
            }
            None => {
                self.entries.push(entry);
                self.changed = true;
            }
        }
    }

    pub fn retain(&mut self, keep: impl FnMut(&Entry) -> bool) {
        let before = self.entries.len();
        self.entries.retain(keep);
        self.changed |= self.entries.len() != before;
    }

    pub fn update(&mut self, mut change: impl FnMut(&mut Entry)) {
        for entry in &mut self.entries {
            let before = entry.clone();
            change(entry);
            self.changed |= *entry != before;
        }
    }

    pub fn hide(&mut self, which: impl Fn(&Entry) -> bool) {
        for entry in self.entries.iter_mut().filter(|entry| !entry.hidden && which(entry)) {
            entry.hidden = true;
            self.changed = true;
        }
    }

    /// Writes only after changes. Without a path nothing is stored.
    pub fn save(&mut self) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        if let (Some(path), Ok(bytes)) = (&self.path, serde_json::to_vec_pretty(&self.entries)) {
            let _ = path.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(path, bytes);
        }
    }
}
