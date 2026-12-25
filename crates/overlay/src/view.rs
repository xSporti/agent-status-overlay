//! Draws the cards and reports what the user did. Knows nothing about windows or pipes.

use agent_status_core::language::tr;
use agent_status_core::protocol::{Decision, Kind, Pending, Question, suggestion_label};
use agent_status_core::snapshot::{Card, State};
use agent_status_core::usage::{Usage, Window};
use crate::theme::{self, Icon, LINK, MUTED, Node, WAITING, small, strong};
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense, Ui,
};
use std::collections::HashMap;

pub const WIDTH: f32 = 400.0;
/// Steps shown in the history of a session.
const STEPS: usize = 6;
/// Limits older than this say so.
const STALE_MS: u64 = 15 * 60_000;
/// Decisions are locked this long after the list of requests changed. This stops
/// clicks that were meant for whatever was under the cursor before.
pub const LOCK_MS: u64 = 600;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Decide(u64, Decision),
    /// Bring the VS Code window of this project to the front.
    ShowProject(String),
    /// A text field was clicked and needs the keyboard.
    TakeKeyboard,
    /// Empty the list of done sessions.
    ClearDone,
    Drag,
    /// To the monitor on the left (-1) or right (1).
    Monitor(isize),
    /// Turn the sounds off or on.
    Mute(bool),
    Quit,
}

#[derive(Default)]
struct Draft {
    /// Reason for a denial.
    reason: String,
    /// Selected option indices and free text, per question.
    answers: Vec<(Vec<usize>, String)>,
}

#[derive(Default)]
pub struct View {
    pub collapsed: bool,
    pub muted: bool,
    /// The desktop shows through blurred, so the background is only a tint.
    glass: bool,
    /// Nothing but done sessions. The view then folds itself, unless the user unfolds it.
    quiet: bool,
    folded_itself: bool,
    /// The session whose details are shown.
    opened: Option<String>,
    /// The list of done sessions is shown in full.
    all_done: bool,
    drafts: HashMap<u64, Draft>,
    open: Vec<u64>,
    changed_ms: u64,
}

impl View {
    pub fn new(glass: bool, muted: bool) -> Self {
        Self { glass, muted, ..Self::default() }
    }

    /// Shows the details of this session.
    pub fn open(&mut self, session_id: &str) {
        self.opened = Some(session_id.to_owned());
    }

    /// Returns the actions and the height the content wants.
    pub fn show(&mut self, ui: &mut Ui, cards: &[Card], usage: Option<&Usage>, now_ms: u64) -> (Vec<Action>, f32) {
        let mut actions = Vec::new();
        self.track(cards, now_ms);
        let locked = now_ms.saturating_sub(self.changed_ms) < LOCK_MS;
        if locked {
            ui.ctx().request_repaint_after_secs(0.1);
        }
        let mut height = 0.0;
        let background = if self.glass { theme::GLASS } else { theme::SOLID };
        Frame::new().fill(background).inner_margin(Margin::same(theme::WINDOW_MARGIN)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let top = ui.cursor().top();
            let tip = self.header(ui, cards, usage, now_ms, &mut actions);
            height = ui.cursor().top() - top;
            // Tooltips cannot leave the window, so a folded one grows to make room.
            let room = tip.map_or(0.0, |tip| height + tip + 24.0);
            if !self.collapsed {
                let list = ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for card in cards.iter().filter(|card| card.state != State::Done) {
                        ui.add_space(theme::CARD_GAP - ui.spacing().item_spacing.y);
                        ui.push_id(&card.session_id, |ui| self.card(ui, card, now_ms, locked, &mut actions));
                    }
                    let done: Vec<&Card> = cards.iter().filter(|card| card.state == State::Done).collect();
                    if !done.is_empty() {
                        ui.add_space(theme::CARD_GAP - ui.spacing().item_spacing.y);
                        self.done(ui, &done, now_ms, &mut actions);
                    }
                });
                height += list.content_size.y;
            }
            height = height.max(room);
        });
        (actions, height + 2.0 * f32::from(theme::WINDOW_MARGIN))
    }

    fn track(&mut self, cards: &[Card], now_ms: u64) {
        let quiet = cards.iter().all(|card| card.state == State::Done);
        if quiet != self.quiet {
            self.quiet = quiet;
            if quiet && !self.collapsed {
                (self.collapsed, self.folded_itself) = (true, true);
            } else if !quiet && self.folded_itself {
                (self.collapsed, self.folded_itself) = (false, false);
            }
        }
        let open: Vec<u64> = cards.iter().flat_map(|card| &card.pending).map(|pending| pending.id).collect();
        if open == self.open {
            return;
        }
        if open.iter().any(|id| !self.open.contains(id)) {
            self.collapsed = false;
        }
        self.drafts.retain(|id, _| open.contains(id));
        self.open = open;
        self.changed_ms = now_ms;
    }

    /// Returns the height of the limit details while the pointer is on a limit.
    fn header(&mut self, ui: &mut Ui, cards: &[Card], usage: Option<&Usage>, now_ms: u64, actions: &mut Vec<Action>) -> Option<f32> {
        let mut tip = None;
        let bar = ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::GAUGE_SIZE),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if theme::icon(ui, Icon::Close, "×", tr("Beenden", "Quit")).clicked() {
                    actions.push(Action::Quit);
                }
                let (sign, name, hint) = if self.collapsed {
                    (Icon::Down, "+", tr("Aufklappen", "Expand"))
                } else {
                    (Icon::Up, "–", tr("Einklappen", "Collapse"))
                };
                if theme::icon(ui, sign, name, hint).clicked() {
                    self.collapsed = !self.collapsed;
                    self.folded_itself = false;
                }
                let (sign, hint) = if self.muted { (Icon::Muted, tr("Ton einschalten", "Turn sound on")) } else { (Icon::Sound, tr("Ton ausschalten", "Turn sound off")) };
                if theme::icon(ui, sign, hint, hint).clicked() {
                    self.muted = !self.muted;
                    actions.push(Action::Mute(self.muted));
                }
                for (sign, hint, step) in [(Icon::Right, tr("Monitor rechts", "Monitor to the right"), 1), (Icon::Left, tr("Monitor links", "Monitor to the left"), -1)] {
                    if theme::icon(ui, sign, hint, hint).clicked() {
                        actions.push(Action::Monitor(step));
                    }
                }
                // The rest of the bar moves the window.
                let rest = ui.available_rect_before_wrap();
                if ui.interact(rest, ui.scope_id().with("drag"), Sense::drag()).drag_started() {
                    actions.push(Action::Drag);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add_space(4.0);
                    if let Some(usage) = usage {
                        for (name, window) in [(tr("5-Stunden-Limit", "5-hour limit"), usage.five_hour), (tr("Wochenlimit", "Weekly limit"), usage.seven_day)] {
                            if let Some(window) = window {
                                tip = limit(ui, name, window, usage.fetched_at, now_ms).or(tip);
                            }
                        }
                        ui.add_space(6.0);
                    }
                    let waiting = cards.iter().filter(|card| card.needs_user()).count();
                    let working = cards.iter().filter(|card| card.state == State::Working).count();
                    for (count, name, color, filled) in [
                        (waiting, tr("wartet", "waiting"), WAITING, true),
                        (working, tr("arbeitet", "working"), theme::WORKING, false),
                        (cards.len() - waiting - working, tr("fertig", "finished"), theme::FINISHED, true),
                    ] {
                        if count > 0 {
                            theme::count(ui, count, name, color, filled);
                        }
                    }
                });
            },
        );
        ui.advance_cursor_after_rect(bar.response.rect);
        tip
    }

    fn card(&mut self, ui: &mut Ui, card: &Card, now_ms: u64, locked: bool, actions: &mut Vec<Action>) {
        theme::card(ui, card.needs_user(), |ui| {
            let open = self.summary(ui, card);
            // Requests come before the history, whose height changes while working.
            for pending in &card.pending {
                ui.push_id(pending.id, |ui| self.request(ui, pending, locked, actions));
            }
            if open {
                details(ui, card, now_ms, actions);
            }
        });
    }

    /// Title, age and at most one line on what matters now. A click opens or closes the
    /// details. Returns whether they are open.
    fn summary(&mut self, ui: &mut Ui, card: &Card) -> bool {
        let open = self.opened.as_ref() == Some(&card.session_id);
        let (name, color, _) = status(card);
        let row = theme::row(ui, &format!("Details: {}", card.title), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme::chevron(ui, open);
                    ui.add(Label::new(small(age(card.since_ms))).selectable(false));
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        theme::mark(ui, color, card.state != State::Working);
                        ui.add(Label::new(strong(ui, &card.title, theme::SIZE_BODY)).selectable(false).truncate());
                    });
                });
            });
            // The history says the same in full.
            if let Some((text, color)) = preview(card).filter(|_| !open || card.state == State::Waiting) {
                ui.horizontal(|ui| {
                    ui.add_space(theme::MARK_SIZE + ui.spacing().item_spacing.x);
                    theme::lines(ui, text, theme::SIZE_SMALL, color, 1);
                });
            }
        });
        // The mark alone does not tell screen readers the state.
        ui.ctx().accesskit_node_builder(row.id, |node| node.set_description(name));
        if row.clicked() {
            self.opened = (!open).then(|| card.session_id.clone());
        }
        self.opened.as_ref() == Some(&card.session_id)
    }

    /// Done sessions, one line each.
    fn done(&mut self, ui: &mut Ui, cards: &[&Card], now_ms: u64, actions: &mut Vec<Action>) {
        const SHORT: usize = 3;
        theme::card(ui, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(small(tr("Erledigt", "Done")));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(small(tr("Leeren", "Clear")).color(LINK)).clicked() {
                        actions.push(Action::ClearDone);
                    }
                });
            });
            let shown = if self.all_done { cards.len() } else { SHORT };
            for card in cards.iter().take(shown) {
                ui.add_space(theme::SECTION_GAP);
                ui.push_id(&card.session_id, |ui| {
                    if self.summary(ui, card) {
                        details(ui, card, now_ms, actions);
                    }
                });
            }
            if cards.len() > SHORT {
                ui.add_space(theme::SECTION_GAP);
                let count = cards.len();
                let all = tr(format!("Alle {count} anzeigen"), format!("Show all {count}"));
                let text = if self.all_done { tr("Weniger anzeigen", "Show less").into() } else { all };
                if ui.link(small(text).color(LINK)).clicked() {
                    self.all_done = !self.all_done;
                }
            }
        });
    }

    fn request(&mut self, ui: &mut Ui, pending: &Pending, locked: bool, actions: &mut Vec<Action>) {
        let draft = self.drafts.entry(pending.id).or_default();
        ui.add_space(theme::SECTION_GAP);
        if let Some(agent) = &pending.agent_type {
            ui.label(small(format!("Agent {agent}")).color(LINK));
        }
        let allow = match pending.kind() {
            Kind::Question(questions) => {
                draft.answers.resize_with(questions.len(), Default::default);
                for (index, question) in questions.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(theme::SECTION_GAP);
                    }
                    ui.push_id(index, |ui| ask(ui, question, &mut draft.answers[index], actions));
                }
                (tr("Antworten", "Answer"), answers(&questions, &draft.answers).map(Decision::Answer))
            }
            Kind::Plan(plan) => {
                ui.label(strong(ui, tr("Plan freigeben?", "Approve plan?"), theme::SIZE_BODY));
                inset(ui, &plan, 280.0);
                (tr("Plan freigeben", "Approve plan"), Some(Decision::Allow))
            }
            Kind::Permission => {
                ui.label(strong(ui, tr(format!("{} erlauben?", pending.tool_name), format!("Allow {}?", pending.tool_name)), theme::SIZE_BODY));
                let (description, detail) = pending.explained();
                if let Some(description) = description {
                    ui.add(Label::new(description).wrap());
                }
                inset(ui, &detail, 160.0);
                (tr("Erlauben", "Allow"), Some(Decision::Allow))
            }
        };
        ui.add_space(2.0);
        if theme::field(ui, &mut draft.reason, tr("Grund bei Ablehnung (optional)", "Reason for denying (optional)")).clicked() {
            actions.push(Action::TakeKeyboard);
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            let (label, decision) = allow;
            if theme::button(ui, label, width, !locked && decision.is_some(), true).clicked()
                && let Some(decision) = decision
            {
                actions.push(Action::Decide(pending.id, decision));
            }
            if theme::button(ui, tr("Ablehnen", "Deny"), width, !locked, false).clicked() {
                actions.push(Action::Decide(pending.id, Decision::Deny(draft.reason.clone())));
            }
        });
        if !pending.suggestions.is_empty() && !matches!(pending.kind(), Kind::Question(_)) {
            ui.collapsing(small(tr("Erlauben und merken", "Allow and remember")), |ui| {
                for (index, suggestion) in pending.suggestions.iter().enumerate() {
                    let button = Button::new(small(suggestion_label(suggestion)).color(theme::TEXT)).wrap();
                    if ui.add_enabled(!locked, button).clicked() {
                        actions.push(Action::Decide(pending.id, Decision::AllowAlways(index)));
                    }
                }
            });
        }
    }
}

fn ask(ui: &mut Ui, question: &Question, (chosen, text): &mut (Vec<usize>, String), actions: &mut Vec<Action>) {
    ui.add(Label::new(strong(ui, &question.question, theme::SIZE_BODY)).wrap());
    for (index, option) in question.options.iter().enumerate() {
        let selected = chosen.contains(&index);
        let clicked = theme::choice(ui, &option.label, &option.description, selected, question.multi_select).clicked();
        if clicked && question.multi_select {
            if selected { chosen.retain(|known| *known != index) } else { chosen.push(index) }
        } else if clicked {
            *chosen = vec![index];
            text.clear();
        }
    }
    let field = theme::field(ui, text, tr("Eigene Antwort", "Your own answer"));
    if field.clicked() {
        actions.push(Action::TakeKeyboard);
    }
    if field.changed() && !question.multi_select {
        chosen.clear();
    }
}

/// None until every question has an answer.
fn answers(questions: &[Question], drafts: &[(Vec<usize>, String)]) -> Option<Vec<(String, String)>> {
    questions
        .iter()
        .zip(drafts)
        .map(|(question, (chosen, text))| {
            let labels = question.options.iter().enumerate().filter(|(index, _)| chosen.contains(index));
            let mut parts: Vec<&str> = labels.map(|(_, option)| option.label.as_str()).collect();
            if !text.trim().is_empty() {
                parts.push(text.trim());
            }
            (!parts.is_empty()).then(|| (question.question.clone(), parts.join(", ")))
        })
        .collect()
}

fn inset(ui: &mut Ui, text: &str, max_height: f32) {
    let frame = Frame::new().fill(theme::INSET).corner_radius(CornerRadius::same(theme::RADIUS_CONTROL));
    frame.inner_margin(Margin::same(10)).show(ui, |ui| {
        ScrollArea::vertical().max_height(max_height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(Label::new(RichText::new(text).monospace().size(theme::SIZE_SMALL)).wrap());
        });
    });
}

/// The one line under the title, or None if the title is enough.
fn preview(card: &Card) -> Option<(&str, Color32)> {
    if !card.pending.is_empty() {
        return None;
    }
    let question = card.question.as_deref().filter(|_| card.fresh).map(|question| (question, WAITING));
    match card.state {
        State::Waiting => Some((tr("Antwort nur in der Sitzung möglich", "Can only be answered in the session"), WAITING)),
        State::Working => Some((card.action.as_deref().or(card.text.as_deref()).unwrap_or(tr("Denkt nach", "Thinking")), MUTED)),
        State::Finished => question.or(card.question.as_deref().or(card.text.as_deref()).map(|text| (text, MUTED))),
        State::Done => question,
    }
}

/// What happened in this turn, newest first down to the prompt, and where it runs.
fn details(ui: &mut Ui, card: &Card, now_ms: u64, actions: &mut Vec<Action>) {
    let (name, color, text_color) = status(card);
    let ago = |at: Option<u64>| at.map(|at| age(now_ms.saturating_sub(at))).unwrap_or_default();
    let mut nodes = Vec::new();
    if let Some(question) = &card.question {
        let text_color = if card.fresh { WAITING } else { theme::TEXT };
        nodes.push(Node { text: question.clone(), rows: 6, text_color, ..Node::default() });
    }
    for agent in &card.subagents {
        let task = if agent.description.is_empty() { &agent.kind } else { &agent.description };
        let step = agent.step.as_deref().unwrap_or(tr("startet", "starting"));
        nodes.push(Node { text: format!("Agent {task}: {step}"), rows: 2, ..Node::default() });
    }
    let asked = |text: &String| card.question.as_ref() == Some(text);
    for step in card.steps.iter().filter(|step| !(step.said && asked(&step.text))).take(STEPS) {
        // The newest words of a finished session are its result.
        let result = card.state != State::Working && !nodes.iter().any(|node| node.said);
        nodes.push(Node {
            text: step.text.clone(),
            time: ago(step.at_ms),
            said: step.said,
            rows: if !step.said { 1 } else if result { 8 } else { 2 },
            text_color: if step.said { theme::TEXT } else { MUTED },
            ..Node::default()
        });
    }
    // Sessions remembered by older versions have no steps.
    if let Some(text) = card.text.as_ref().filter(|text| card.steps.is_empty() && !asked(text)) {
        nodes.push(Node { text: text.clone(), rows: 8, ..Node::default() });
    }
    if let Some(prompt) = &card.prompt {
        nodes.push(Node { text: format!("{}: {prompt}", tr("Du", "You")), time: ago(card.prompted_at), rows: 3, hollow: true, ..Node::default() });
    }
    if let Some(newest) = nodes.first_mut() {
        newest.color = color;
        newest.hollow |= card.state == State::Working;
    }
    ui.add_space(theme::SECTION_GAP);
    theme::timeline(ui, &nodes);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some((tokens, size)) = card.context {
                let percent = tokens as f32 / size as f32 * 100.0;
                ui.add(Label::new(small(format!("{} {}", tr("Kontext", "Context"), share(percent))).color(theme::level(percent).0)).selectable(false))
                    .on_hover_text(small(format!("{}k {} {}k {}", tokens / 1000, tr("von", "of"), size / 1000, tr("Tokens", "tokens"))));
            }
            if card.source == "VS Code" && ui.link(small(tr("Fenster zeigen", "Show window")).color(LINK)).clicked() {
                actions.push(Action::ShowProject(card.project.clone()));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let text = format!("{name} · {} · {}", card.project, card.source);
                ui.add(Label::new(small(text).color(text_color)).selectable(false).truncate());
            });
        });
    });
}

/// A plan limit as a ring with its number. Returns the height of the details while they show.
fn limit(ui: &mut Ui, name: &str, window: Window, fetched_at: u64, now_ms: u64) -> Option<f32> {
    let left = window.resets_at.map(|at| at.saturating_sub(now_ms));
    // After the reset the old number is wrong, and the new window starts empty.
    let percent = if left == Some(0) { 0.0 } else { window.percent };
    let mut height = None;
    theme::gauge(ui, percent, &format!("{name} {}", share(percent))).on_hover_ui(|ui| {
        ui.set_width(170.0);
        ui.label(strong(ui, name, theme::SIZE_BODY));
        ui.label(small(format!("{} {}", share(percent), tr("verbraucht", "used"))).color(theme::TEXT));
        if let Some(left) = left.filter(|left| *left > 0) {
            ui.label(small(format!("{} {}", tr("neu in", "resets in"), remaining(left))));
        }
        let age_ms = now_ms.saturating_sub(fetched_at);
        if age_ms > STALE_MS {
            ui.label(small(tr(format!("Stand vor {}", age(age_ms)), format!("Updated {} ago", age(age_ms)))));
        }
        height = Some(ui.min_rect().height());
    });
    height
}

fn share(percent: f32) -> String {
    tr(format!("{percent:.0} %"), format!("{percent:.0}%"))
}

fn remaining(ms: u64) -> String {
    match ms / 60_000 {
        minutes @ 0..60 => format!("{} min", minutes.max(1)),
        minutes @ 60..2880 => format!("{} h {} min", minutes / 60, minutes % 60),
        minutes => format!("{} {}", minutes / 1440, tr("Tagen", "days")),
    }
}

/// Name, dot color and text color. Only what needs the user gets colored text.
fn status(card: &Card) -> (&'static str, Color32, Color32) {
    match card.state {
        State::Waiting => (tr("wartet", "waiting"), WAITING, WAITING),
        State::Working => (tr("arbeitet", "working"), theme::WORKING, MUTED),
        // Older ones were mostly continued in another chat, so they lose their color.
        _ if !card.fresh => (if card.question.is_some() { tr("Rückfrage", "question") } else { tr("fertig", "finished") }, MUTED, MUTED),
        _ if card.question.is_some() => (tr("Rückfrage", "question"), WAITING, WAITING),
        _ => (tr("fertig", "finished"), theme::FINISHED, MUTED),
    }
}

fn age(ms: u64) -> String {
    match ms / 1000 {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}
