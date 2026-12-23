//! Draws the cards and reports what the user did. Knows nothing about windows or pipes.

use agent_status_core::protocol::{Decision, Kind, Pending, Question, suggestion_label};
use agent_status_core::snapshot::{Card, State};
use agent_status_core::usage::{Usage, Window};
use crate::theme::{self, Icon, LINK, MUTED, WAITING, small, strong};
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense, Ui,
};
use std::collections::HashMap;

pub const WIDTH: f32 = 400.0;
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
    NextMonitor,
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
    /// Done sessions: the one shown in full, and whether the list is.
    opened: Option<String>,
    all_done: bool,
    drafts: HashMap<u64, Draft>,
    open: Vec<u64>,
    changed_ms: u64,
}

impl View {
    pub fn new(glass: bool, muted: bool) -> Self {
        Self { glass, muted, ..Self::default() }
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
            self.header(ui, cards, &mut actions);
            if let Some(usage) = usage {
                limits(ui, usage, now_ms);
            }
            height = ui.cursor().top() - top;
            if !self.collapsed {
                let list = ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for card in cards.iter().filter(|card| card.state != State::Done) {
                        ui.add_space(theme::CARD_GAP - ui.spacing().item_spacing.y);
                        ui.push_id(&card.session_id, |ui| self.card(ui, card, locked, &mut actions));
                    }
                    let done: Vec<&Card> = cards.iter().filter(|card| card.state == State::Done).collect();
                    if !done.is_empty() {
                        ui.add_space(theme::CARD_GAP - ui.spacing().item_spacing.y);
                        self.done(ui, &done, &mut actions);
                    }
                });
                height += list.content_size.y;
            }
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

    fn header(&mut self, ui: &mut Ui, cards: &[Card], actions: &mut Vec<Action>) {
        let bar = ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), theme::ICON_SIZE),
            Layout::right_to_left(Align::Center),
            |ui| {
                if theme::icon(ui, Icon::Close, "×", "Beenden").clicked() {
                    actions.push(Action::Quit);
                }
                let (sign, name, hint) = if self.collapsed {
                    (Icon::Expand, "+", "Aufklappen")
                } else {
                    (Icon::Collapse, "–", "Einklappen")
                };
                if theme::icon(ui, sign, name, hint).clicked() {
                    self.collapsed = !self.collapsed;
                    self.folded_itself = false;
                }
                if theme::icon(ui, Icon::Monitor, "Monitor", "Auf den nächsten Monitor").clicked() {
                    actions.push(Action::NextMonitor);
                }
                let (sign, hint) = if self.muted { (Icon::Muted, "Ton einschalten") } else { (Icon::Sound, "Ton ausschalten") };
                if theme::icon(ui, sign, hint, hint).clicked() {
                    self.muted = !self.muted;
                    actions.push(Action::Mute(self.muted));
                }
                // The rest of the bar moves the window.
                let rest = ui.available_rect_before_wrap();
                if ui.interact(rest, ui.scope_id().with("drag"), Sense::drag()).drag_started() {
                    actions.push(Action::Drag);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add_space(4.0);
                    ui.add(Label::new(strong(ui, "Claude", theme::SIZE_TITLE)).selectable(false));
                    let waiting = cards.iter().filter(|card| card.needs_user()).count();
                    let working = cards.iter().filter(|card| card.state == State::Working).count();
                    for (count, name, color, text_color) in [
                        (waiting, "wartet", WAITING, WAITING),
                        (working, "arbeitet", theme::WORKING, MUTED),
                        (cards.len() - waiting - working, "fertig", theme::FINISHED, MUTED),
                    ] {
                        if count > 0 {
                            theme::state(ui, &format!("{count} {name}"), color, text_color);
                        }
                    }
                });
            },
        );
        ui.advance_cursor_after_rect(bar.response.rect);
    }

    fn card(&mut self, ui: &mut Ui, card: &Card, locked: bool, actions: &mut Vec<Action>) {
        let (name, color, text_color) = status(card);
        theme::card(ui, card.needs_user(), |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = format!("{name} {}", age(card.since_ms));
                    ui.label(small(text).color(text_color));
                    ui.add_space(-3.0);
                    theme::dot(ui, color);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(strong(ui, &card.title, theme::SIZE_TITLE)).truncate());
                    });
                });
            });
            origin(ui, card, actions);
            if let Some(prompt) = card.prompt.as_ref().filter(|prompt| **prompt != card.title) {
                theme::lines(ui, &format!("Auftrag: {prompt}"), theme::SIZE_SMALL, MUTED, 2);
            }
            // Requests come before the live lines, whose height changes while working.
            for pending in &card.pending {
                ui.push_id(pending.id, |ui| self.request(ui, pending, locked, actions));
            }
            if card.state == State::Waiting && card.pending.is_empty() {
                ui.label(RichText::new("Wartet auf dich. Antwort nur in der Sitzung möglich.").color(WAITING));
            }
            if card.pending.is_empty() {
                ui.add_space(2.0);
                result(ui, card, if card.state == State::Finished { 5 } else { 3 });
                if let Some(action) = &card.action {
                    theme::lines(ui, &format!("Jetzt: {action}"), theme::SIZE_SMALL, LINK, 1);
                }
            }
            for agent in &card.subagents {
                ui.add_space(2.0);
                ui.add(Label::new(small(format!("Agent: {}", if agent.description.is_empty() { &agent.kind } else { &agent.description })).color(theme::TEXT)).truncate());
                ui.indent("step", |ui| {
                    ui.add(Label::new(small(agent.step.as_deref().unwrap_or("startet"))).truncate());
                });
            }
        });
    }

    /// Done sessions, one compact row each. A click shows the whole result.
    fn done(&mut self, ui: &mut Ui, cards: &[&Card], actions: &mut Vec<Action>) {
        const SHORT: usize = 4;
        theme::card(ui, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(strong(ui, "Erledigt", theme::SIZE_BODY));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.link(small("Leeren").color(LINK)).clicked() {
                        actions.push(Action::ClearDone);
                    }
                });
            });
            let shown = if self.all_done { cards.len() } else { SHORT };
            for card in cards.iter().take(shown) {
                ui.add_space(theme::SECTION_GAP);
                ui.push_id(&card.session_id, |ui| {
                    let open = self.opened.as_ref() == Some(&card.session_id);
                    let clicked = theme::row(ui, &format!("Details: {}", card.title), |ui| {
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add(Label::new(small(format!("vor {}", age(card.since_ms)))).selectable(false));
                                    theme::dot(ui, status(card).1);
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        let title = strong(ui, &card.title, theme::SIZE_BODY);
                                        ui.add(Label::new(title).selectable(false).truncate());
                                    });
                                });
                            });
                            if open {
                                result(ui, card, 12);
                            } else if let Some(question) = &card.question {
                                theme::lines(ui, question, theme::SIZE_SMALL, status(card).2, 1);
                            } else if let Some(text) = &card.text {
                                theme::lines(ui, text, theme::SIZE_SMALL, MUTED, 1);
                            }
                        });
                    })
                    .clicked();
                    if open {
                        if let Some(prompt) = &card.prompt {
                            theme::lines(ui, &format!("Auftrag: {prompt}"), theme::SIZE_SMALL, MUTED, 2);
                        }
                        self::origin(ui, card, actions);
                    }
                    if clicked {
                        self.opened = (!open).then(|| card.session_id.clone());
                    }
                });
            }
            if cards.len() > SHORT {
                ui.add_space(theme::SECTION_GAP);
                let text = if self.all_done { "Weniger anzeigen".into() } else { format!("Alle {} anzeigen", cards.len()) };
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
                ("Antworten", answers(&questions, &draft.answers).map(Decision::Answer))
            }
            Kind::Plan(plan) => {
                ui.label(strong(ui, "Plan freigeben?", theme::SIZE_BODY));
                inset(ui, &plan, 280.0);
                ("Plan freigeben", Some(Decision::Allow))
            }
            Kind::Permission => {
                ui.label(strong(ui, format!("{} erlauben?", pending.tool_name), theme::SIZE_BODY));
                let (description, detail) = pending.explained();
                if let Some(description) = description {
                    ui.add(Label::new(description).wrap());
                }
                inset(ui, &detail, 160.0);
                ("Erlauben", Some(Decision::Allow))
            }
        };
        ui.add_space(2.0);
        if theme::field(ui, &mut draft.reason, "Grund bei Ablehnung (optional)").clicked() {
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
            if theme::button(ui, "Ablehnen", width, !locked, false).clicked() {
                actions.push(Action::Decide(pending.id, Decision::Deny(draft.reason.clone())));
            }
        });
        if !pending.suggestions.is_empty() && !matches!(pending.kind(), Kind::Question(_)) {
            ui.collapsing(small("Erlauben und merken"), |ui| {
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
    let field = theme::field(ui, text, "Eigene Antwort");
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

/// Project, program, and the way to the window.
fn origin(ui: &mut Ui, card: &Card, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(small(format!("{} · {}", card.project, card.source)));
        if card.source == "VS Code" && ui.link(small("Fenster zeigen").color(LINK)).clicked() {
            actions.push(Action::ShowProject(card.project.clone()));
        }
        if let Some((tokens, size)) = card.context {
            let percent = tokens as f32 / size as f32 * 100.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = format!("Kontext {}k · {percent:.0} %", tokens / 1000);
                ui.add(Label::new(small(text).color(theme::level(percent).0)).truncate());
            });
        }
    });
}

/// The plan limits side by side. They stay visible while the list is folded.
fn limits(ui: &mut Ui, usage: &Usage, now_ms: u64) {
    ui.add_space(theme::SECTION_GAP);
    let known = [("5 Stunden", usage.five_hour), ("Woche", usage.seven_day)];
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let gap = 20.0;
        let width = (ui.available_width() - gap - 8.0) / 2.0;
        ui.add_space(4.0);
        for (index, (name, window)) in known.into_iter().enumerate() {
            let Some(window) = window else { continue };
            if index > 0 {
                ui.add_space(gap);
            }
            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                limit(ui, name, window, now_ms);
            });
        }
    });
    let age_ms = now_ms.saturating_sub(usage.fetched_at);
    if age_ms > STALE_MS {
        ui.label(small(format!(" Limits: Stand vor {}", age(age_ms))));
    }
}

fn limit(ui: &mut Ui, name: &str, window: Window, now_ms: u64) {
    let left = window.resets_at.map(|at| at.saturating_sub(now_ms));
    // After the reset the old number is wrong, and the new window starts empty.
    let percent = if left == Some(0) { 0.0 } else { window.percent };
    ui.horizontal(|ui| {
        ui.label(small(format!("{name} {percent:.0} %")).color(match theme::level(percent).0 {
            MUTED => theme::TEXT,
            color => color,
        }));
        if let Some(left) = left.filter(|left| *left > 0) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(small(format!("neu in {}", remaining(left)))));
        }
    });
    theme::bar(ui, percent, ui.available_width());
}

fn remaining(ms: u64) -> String {
    match ms / 60_000 {
        minutes @ 0..60 => format!("{} min", minutes.max(1)),
        minutes @ 60..2880 => format!("{} h {} min", minutes / 60, minutes % 60),
        minutes => format!("{} Tagen", minutes / 1440),
    }
}

/// What Claude said, and the question it ended with.
fn result(ui: &mut Ui, card: &Card, rows: usize) {
    if let Some(text) = card.text.as_ref().filter(|text| card.question.as_ref() != Some(text)) {
        theme::lines(ui, text, theme::SIZE_BODY, theme::TEXT, rows);
    }
    if let Some(question) = &card.question {
        theme::lines(ui, question, theme::SIZE_BODY, if card.fresh { WAITING } else { theme::TEXT }, rows);
    }
}

/// Name, dot color and text color. Only what needs the user gets colored text.
fn status(card: &Card) -> (&'static str, Color32, Color32) {
    match card.state {
        State::Waiting => ("wartet", WAITING, WAITING),
        State::Working => ("arbeitet", theme::WORKING, MUTED),
        // Older ones were mostly continued in another chat, so they lose their color.
        _ if !card.fresh => (if card.question.is_some() { "Rückfrage" } else { "fertig" }, MUTED, MUTED),
        _ if card.question.is_some() => ("Rückfrage", WAITING, WAITING),
        _ => ("fertig", theme::FINISHED, MUTED),
    }
}

fn age(ms: u64) -> String {
    match ms / 1000 {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}
