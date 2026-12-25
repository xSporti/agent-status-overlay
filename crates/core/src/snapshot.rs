//! Combines registry, transcripts and pending requests into what the user sees.

use crate::history::{Entry, History};
use crate::protocol::Pending;
use crate::registry::{self, Session};
use crate::transcript::{Context, Reader, Step, Subagent};
use crate::usage;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Waiting,
    Working,
    /// Just finished, still worth a full card.
    Finished,
    /// Finished a while ago or closed, only listed.
    Done,
}

/// How long finished sessions stay, counted from their end.
#[derive(Debug, Clone, Copy)]
pub struct Keep {
    pub finished_ms: u64,
    pub done_ms: u64,
    /// How long they are highlighted.
    pub highlight_ms: u64,
}

impl Keep {
    fn state(self, finished_at: u64, now: u64) -> Option<State> {
        match now.saturating_sub(finished_at) {
            age if age < self.finished_ms => Some(State::Finished),
            age if age < self.done_ms => Some(State::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Card {
    pub session_id: String,
    pub title: String,
    pub project: String,
    pub cwd: String,
    pub source: String,
    pub state: State,
    /// Finished so recently that it deserves color. Always true for active sessions.
    pub fresh: bool,
    pub since_ms: u64,
    /// Tokens in the chat, and how many fit.
    pub context: Option<(u64, u64)>,
    pub waiting_for: Option<String>,
    pub prompt: Option<String>,
    /// What Claude said last. For finished sessions this is the result.
    pub text: Option<String>,
    /// The question the last answer ends with.
    pub question: Option<String>,
    /// What Claude is doing right now.
    pub action: Option<String>,
    /// The latest steps of this turn, newest first.
    pub steps: Vec<Step>,
    pub prompted_at: Option<u64>,
    pub subagents: Vec<Subagent>,
    pub pending: Vec<Pending>,
}

/// State of a session, or None if it should not be shown.
pub fn state_of(session: &Session, has_pending: bool, now: u64, keep: Keep) -> Option<State> {
    if has_pending {
        return Some(State::Waiting);
    }
    match session.status.as_deref() {
        Some("waiting") => Some(State::Waiting),
        // Sessions that were only opened, never prompted, are not "finished".
        Some("idle") => session.prompted_at.and_then(|_| keep.state(session.status_updated_at, now)),
        Some(_) => Some(State::Working),
        None => None,
    }
}

pub struct Collector {
    claude_dir: PathBuf,
    reader: Reader,
    alive: fn(&Session) -> bool,
    history: History,
}

impl Card {
    /// Something only the user can answer, and recent enough to still matter.
    pub fn needs_user(&self) -> bool {
        self.state == State::Waiting || (self.question.is_some() && self.fresh)
    }
}

impl Collector {
    pub fn new(claude_dir: PathBuf) -> Self {
        Self::with_liveness(claude_dir, registry::is_alive)
    }

    pub fn with_liveness(claude_dir: PathBuf, alive: fn(&Session) -> bool) -> Self {
        Self { claude_dir, reader: Reader::default(), alive, history: History::default() }
    }

    /// Remembers finished sessions in this file.
    pub fn with_history(mut self, path: PathBuf) -> Self {
        self.history = History::load(path);
        self
    }

    /// Clears the list of done sessions. Full cards stay.
    pub fn clear_done(&mut self, now: u64, keep: Keep) {
        self.history.hide(|entry| keep.state(entry.finished_at, now) != Some(State::Finished));
        self.history.save();
    }

    /// Words all steps anew after the language changed. Steps whose transcript is gone stay as they are.
    pub fn retell(&mut self) {
        let Self { claude_dir, reader, history, .. } = self;
        reader.expire();
        history.update(|entry| {
            let activity = reader.activity(claude_dir, &entry.session_id);
            if !activity.steps.is_empty() {
                entry.steps = activity.steps;
                entry.text = activity.text.or(entry.text.take());
            }
        });
    }

    pub fn sessions(&self) -> Vec<Session> {
        let own = usage::own_dir();
        let ours = |session: &Session| Path::new(&session.cwd.to_lowercase()) == Path::new(&own.to_string_lossy().to_lowercase());
        registry::read(&self.claude_dir).into_iter().filter(|session| !ours(session) && (self.alive)(session)).collect()
    }

    pub fn cards(&mut self, sessions: &[Session], pending: &[Pending], now: u64, keep: Keep) -> Vec<Card> {
        let mut cards: Vec<Card> = Vec::new();
        let settings: Value = std::fs::read(self.claude_dir.join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let filled = |context: &Option<Context>| {
            context.as_ref().map(|context| (context.tokens, usage::context_window(&settings, &context.model)))
        };
        for session in sessions {
            let own: Vec<Pending> =
                pending.iter().filter(|p| p.session_id == session.session_id).cloned().collect();
            let Some(state) = state_of(session, !own.is_empty(), now, keep) else {
                self.history.retain(|entry| entry.session_id != session.session_id);
                continue;
            };
            let activity = self.reader.activity(&self.claude_dir, &session.session_id);
            let subagents = self.reader.running_subagents(&self.claude_dir, &session.session_id, now);
            let project = project_name(&session.cwd);
            let named = session.name.clone().filter(|_| session.name_source.as_deref() != Some("derived"));
            let since = if state == State::Working { session.prompted_at } else { None };
            let card = Card {
                session_id: session.session_id.clone(),
                title: named.or_else(|| activity.prompt.clone()).or_else(|| session.name.clone()).unwrap_or_else(|| project.clone()),
                project,
                cwd: session.cwd.clone(),
                source: source_label(session.entrypoint.as_deref()).into(),
                state,
                fresh: true,
                context: filled(&activity.context),
                since_ms: now.saturating_sub(since.unwrap_or(session.status_updated_at)),
                waiting_for: session.waiting_for.clone(),
                prompt: activity.prompt,
                text: activity.text,
                // While Claude works on, a question in its text was not meant to be answered.
                question: activity.question.filter(|_| matches!(state, State::Finished | State::Done)),
                action: activity.action,
                steps: activity.steps,
                prompted_at: activity.prompted_at,
                subagents,
                pending: own,
            };
            // Finished sessions come back out of the history below, open or closed.
            if matches!(state, State::Finished | State::Done) {
                self.history.record(entry(card, activity.context, session.status_updated_at));
            } else {
                self.history.retain(|entry| entry.session_id != card.session_id);
                cards.push(card);
            }
        }
        self.history.retain(|entry| keep.state(entry.finished_at, now).is_some());
        self.history.save();
        for entry in self.history.entries() {
            let Some(state) = keep.state(entry.finished_at, now) else { continue };
            let open = sessions.iter().any(|session| session.session_id == entry.session_id);
            // Scripted runs (SDK) end by the dozen. They leave with their process.
            if (entry.hidden && state == State::Done) || (!open && entry.source == "SDK") {
                continue;
            }
            cards.push(Card {
                fresh: now.saturating_sub(entry.finished_at) < keep.highlight_ms,
                context: filled(&entry.context),
                ..finished_card(entry, state, now)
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
                source: "Claude".into(),
                state: State::Waiting,
                fresh: true,
                context: None,
                since_ms: now.saturating_sub(request.received_ms),
                waiting_for: None,
                prompt: None,
                text: None,
                question: None,
                action: None,
                steps: Vec::new(),
                prompted_at: None,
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

fn entry(card: Card, context: Option<Context>, finished_at: u64) -> Entry {
    Entry {
        session_id: card.session_id,
        title: card.title,
        project: card.project,
        cwd: card.cwd,
        source: card.source,
        finished_at,
        prompt: card.prompt,
        text: card.text,
        question: card.question,
        context,
        steps: card.steps,
        prompted_at: card.prompted_at,
        hidden: false,
    }
}

fn finished_card(entry: &Entry, state: State, now: u64) -> Card {
    let entry = entry.clone();
    Card {
        session_id: entry.session_id,
        title: entry.title,
        project: entry.project,
        cwd: entry.cwd,
        source: entry.source,
        state,
        fresh: true,
        context: None,
        since_ms: now.saturating_sub(entry.finished_at),
        waiting_for: None,
        prompt: entry.prompt,
        text: entry.text,
        question: entry.question,
        action: None,
        steps: entry.steps,
        prompted_at: entry.prompted_at,
        subagents: Vec::new(),
        pending: Vec::new(),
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
