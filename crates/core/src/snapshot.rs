//! Combines registry, transcripts and pending requests into what the user sees.

use crate::protocol::Pending;
use crate::registry::{self, Session};
use crate::transcript::{Reader, Subagent};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Waiting,
    Working,
    Finished,
}

#[derive(Debug, Clone)]
pub struct Card {
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub source: &'static str,
    pub state: State,
    pub since_ms: u64,
    pub waiting_for: Option<String>,
    pub prompt: Option<String>,
    pub step: Option<String>,
    pub subagents: Vec<Subagent>,
    pub pending: Vec<Pending>,
}

/// State of a session, or None if it should not be shown.
pub fn state_of(session: &Session, has_pending: bool, now: u64, finished_ms: u64) -> Option<State> {
    if has_pending {
        return Some(State::Waiting);
    }
    match session.status.as_deref() {
        Some("waiting") => Some(State::Waiting),
        Some("idle") => {
            // Sessions that were only opened, never prompted, are not "finished".
            let recent = now.saturating_sub(session.status_updated_at) < finished_ms;
            (session.prompted_at.is_some() && recent).then_some(State::Finished)
        }
        Some(_) => Some(State::Working),
        None => None,
    }
}

pub struct Collector {
    claude_dir: PathBuf,
    reader: Reader,
    alive: fn(&Session) -> bool,
}

impl Collector {
    pub fn new(claude_dir: PathBuf) -> Self {
        Self::with_liveness(claude_dir, registry::is_alive)
    }

    pub fn with_liveness(claude_dir: PathBuf, alive: fn(&Session) -> bool) -> Self {
        Self { claude_dir, reader: Reader::default(), alive }
    }

    pub fn sessions(&self) -> Vec<Session> {
        registry::read(&self.claude_dir).into_iter().filter(self.alive).collect()
    }

    pub fn cards(&mut self, sessions: &[Session], pending: &[Pending], now: u64, finished_ms: u64) -> Vec<Card> {
        let mut cards: Vec<Card> = Vec::new();
        for session in sessions {
            let own: Vec<Pending> =
                pending.iter().filter(|p| p.session_id == session.session_id).cloned().collect();
            let Some(state) = state_of(session, !own.is_empty(), now, finished_ms) else { continue };
            let activity = self.reader.activity(&self.claude_dir, &session.session_id);
            let subagents = self.reader.running_subagents(&self.claude_dir, &session.session_id, now);
            let project = project_name(&session.cwd);
            cards.push(Card {
                session_id: session.session_id.clone(),
                title: session.name.clone().unwrap_or_else(|| project.clone()),
                project,
                cwd: session.cwd.clone(),
                source: source_label(session.entrypoint.as_deref()),
                state,
                since_ms: now.saturating_sub(session.status_updated_at),
                waiting_for: session.waiting_for.clone(),
                prompt: activity.prompt,
                step: activity.step,
                subagents,
                pending: own,
            });
        }
        // A request must never be invisible, even if the registry has no entry for it.
        for request in pending {
            if let Some(card) = cards.iter_mut().find(|card| card.session_id == request.session_id) {
                if !card.pending.iter().any(|known| known.id == request.id) {
                    card.pending.push(request.clone());
                }
                continue;
            }
            let project = project_name(&request.cwd);
            cards.push(Card {
                session_id: request.session_id.clone(),
                title: project.clone(),
                project,
                cwd: request.cwd.clone(),
                source: "Claude",
                state: State::Waiting,
                since_ms: now.saturating_sub(request.received_ms),
                waiting_for: None,
                prompt: None,
                step: None,
                subagents: Vec::new(),
                pending: vec![request.clone()],
            });
        }
        // Waiting: oldest first, so a new request never moves the buttons of an older one.
        cards.sort_by_key(|card| {
            let age = if card.state == State::Waiting { u64::MAX - card.since_ms } else { card.since_ms };
            (card.state, age, card.session_id.clone())
        });
        cards
    }
}

fn project_name(cwd: &str) -> String {
    Path::new(cwd).file_name().map_or_else(|| cwd.to_owned(), |name| name.to_string_lossy().into_owned())
}

fn source_label(entrypoint: Option<&str>) -> &'static str {
    match entrypoint {
        Some("claude-vscode") => "VS Code",
        Some("claude-desktop") => "Desktop",
        Some("cli") => "CLI",
        Some(other) if other.starts_with("sdk") => "SDK",
        _ => "Claude",
    }
}
