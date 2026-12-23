//! Draws the cards and reports what the user did. Knows nothing about windows or pipes.

use agent_status_core::protocol::{Decision, Kind, Pending, Question, suggestion_label};
use agent_status_core::snapshot::{Card, State};
use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    TextEdit, TextStyle, Ui,
};
use std::collections::HashMap;

pub const WIDTH: f32 = 400.0;
/// Decisions are locked this long after the list of requests changed. This stops
/// clicks that were meant for whatever was under the cursor before.
pub const LOCK_MS: u64 = 600;

const BACKGROUND: Color32 = Color32::from_rgb(0x14, 0x16, 0x1b);
const CARD: Color32 = Color32::from_rgb(0x1e, 0x21, 0x29);
const INSET: Color32 = Color32::from_rgb(0x12, 0x14, 0x19);
const LINE: Color32 = Color32::from_rgb(0x30, 0x35, 0x40);
const CONTROL: Color32 = Color32::from_rgb(0x3a, 0x40, 0x4d);
const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xec);
const MUTED: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xae);
const WAITING: Color32 = Color32::from_rgb(0xf2, 0xb8, 0x4b);
const WORKING: Color32 = Color32::from_rgb(0x6a, 0xb0, 0xff);
const FINISHED: Color32 = Color32::from_rgb(0x62, 0xcf, 0x8d);

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Decide(u64, Decision),
    /// Bring the VS Code window of this project to the front.
    ShowProject(String),
    /// A text field was clicked and needs the keyboard.
    TakeKeyboard,
    Drag,
    NextMonitor,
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
    drafts: HashMap<u64, Draft>,
    open: Vec<u64>,
    changed_ms: u64,
}

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = CARD;
        visuals.extreme_bg_color = INSET;
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgb(0x2b, 0x4a, 0x70);
        for widget in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
            widget.corner_radius = CornerRadius::same(5);
        }
        visuals.widgets.inactive.weak_bg_fill = LINE;
        // Fill and outline of radio buttons and checkboxes.
        visuals.widgets.inactive.bg_fill = CONTROL;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, MUTED);
        style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
    });
}

impl View {
    /// Returns the actions and the height the content wants.
    pub fn show(&mut self, ui: &mut Ui, cards: &[Card], now_ms: u64) -> (Vec<Action>, f32) {
        let mut actions = Vec::new();
        self.track(cards, now_ms);
        let locked = now_ms.saturating_sub(self.changed_ms) < LOCK_MS;
        if locked {
            ui.ctx().request_repaint_after_secs(0.1);
        }
        let mut height = 0.0;
        Frame::new().fill(BACKGROUND).inner_margin(Margin::same(8)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let top = ui.cursor().top();
            self.header(ui, cards, &mut actions);
            height = ui.cursor().top() - top;
            if !self.collapsed {
                let list = ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                    for card in cards {
                        ui.push_id(&card.session_id, |ui| self.card(ui, card, locked, &mut actions));
                    }
                });
                height += list.content_size.y;
            }
        });
        (actions, height + 16.0)
    }

    fn track(&mut self, cards: &[Card], now_ms: u64) {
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
            egui::vec2(ui.available_width(), 24.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if icon(ui, "×", "Beenden").clicked() {
                    actions.push(Action::Quit);
                }
                let (sign, hint) = if self.collapsed { ("+", "Aufklappen") } else { ("–", "Einklappen") };
                if icon(ui, sign, hint).clicked() {
                    self.collapsed = !self.collapsed;
                }
                if icon(ui, "Monitor", "Auf den nächsten Monitor").clicked() {
                    actions.push(Action::NextMonitor);
                }
                // The rest of the bar moves the window.
                let rest = ui.available_rect_before_wrap();
                if ui.interact(rest, ui.scope_id().with("drag"), Sense::drag()).drag_started() {
                    actions.push(Action::Drag);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(RichText::new("Claude").strong()).selectable(false));
                    for state in [State::Waiting, State::Working, State::Finished] {
                        let count = cards.iter().filter(|card| card.state == state).count();
                        if count > 0 {
                            let (name, color) = state_text(state);
                            ui.add(Label::new(RichText::new(format!("{count} {name}")).color(color)).selectable(false));
                        }
                    }
                });
            },
        );
        ui.advance_cursor_after_rect(bar.response.rect);
    }

    fn card(&mut self, ui: &mut Ui, card: &Card, locked: bool, actions: &mut Vec<Action>) {
        let (name, color) = state_text(card.state);
        let border = if card.state == State::Waiting { WAITING } else { LINE };
        Frame::new()
            .fill(CARD)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{name} {}", age(card.since_ms))).small().color(color));
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(RichText::new(&card.title).strong()).truncate());
                        });
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} · {}", card.project, card.source)).small().color(MUTED));
                    if card.source == "VS Code" && ui.link(RichText::new("Fenster zeigen").small().underline().color(WORKING)).clicked() {
                        actions.push(Action::ShowProject(card.project.clone()));
                    }
                });
                if let Some(prompt) = &card.prompt {
                    ui.add(Label::new(RichText::new(format!("Du: {prompt}")).small().color(MUTED)).truncate());
                }
                // Requests come before the live lines, whose height changes while working.
                for pending in &card.pending {
                    ui.push_id(pending.id, |ui| self.request(ui, pending, locked, actions));
                }
                if card.state == State::Waiting && card.pending.is_empty() {
                    ui.label(RichText::new("Wartet auf dich. Antwort nur in der Sitzung möglich.").color(WAITING));
                }
                if let (Some(step), true) = (&card.step, card.pending.is_empty()) {
                    ui.add(Label::new(step).truncate());
                }
                for agent in &card.subagents {
                    let step = agent.step.as_deref().unwrap_or("startet");
                    let text = format!("{}: {}\n    {step}", agent.kind, agent.description);
                    for line in text.lines() {
                        ui.add(Label::new(RichText::new(line).small().color(WORKING)).truncate());
                    }
                }
            });
    }

    fn request(&mut self, ui: &mut Ui, pending: &Pending, locked: bool, actions: &mut Vec<Action>) {
        let draft = self.drafts.entry(pending.id).or_default();
        ui.separator();
        if let Some(agent) = &pending.agent_type {
            ui.label(RichText::new(format!("Agent {agent}")).small().color(WORKING));
        }
        let allow = match pending.kind() {
            Kind::Question(questions) => {
                draft.answers.resize_with(questions.len(), Default::default);
                for (index, question) in questions.iter().enumerate() {
                    ui.push_id(index, |ui| ask(ui, question, &mut draft.answers[index], actions));
                }
                ("Antworten", answers(&questions, &draft.answers).map(Decision::Answer))
            }
            Kind::Plan(plan) => {
                ui.label(RichText::new("Plan freigeben?").strong());
                inset(ui, &plan, 280.0);
                ("Plan freigeben", Some(Decision::Allow))
            }
            Kind::Permission => {
                ui.label(RichText::new(format!("{} erlauben?", pending.tool_name)).strong());
                inset(ui, &pending.detail(), 160.0);
                ("Erlauben", Some(Decision::Allow))
            }
        };
        let field = ui.add(
            TextEdit::singleline(&mut draft.reason).hint_text("Grund bei Ablehnung (optional)").desired_width(f32::INFINITY),
        );
        if field.clicked() {
            actions.push(Action::TakeKeyboard);
        }
        ui.horizontal(|ui| {
            let (label, decision) = allow;
            let primary = Button::new(RichText::new(label).strong().color(BACKGROUND)).fill(FINISHED);
            if ui.add_enabled(!locked && decision.is_some(), primary).clicked()
                && let Some(decision) = decision
            {
                actions.push(Action::Decide(pending.id, decision));
            }
            if ui.add_enabled(!locked, Button::new("Ablehnen")).clicked() {
                actions.push(Action::Decide(pending.id, Decision::Deny(draft.reason.clone())));
            }
        });
        if !pending.suggestions.is_empty() && !matches!(pending.kind(), Kind::Question(_)) {
            ui.collapsing(RichText::new("Erlauben und merken").small(), |ui| {
                for (index, suggestion) in pending.suggestions.iter().enumerate() {
                    let button = Button::new(RichText::new(suggestion_label(suggestion)).small()).wrap();
                    if ui.add_enabled(!locked, button).clicked() {
                        actions.push(Action::Decide(pending.id, Decision::AllowAlways(index)));
                    }
                }
            });
        }
    }
}

fn ask(ui: &mut Ui, question: &Question, (chosen, text): &mut (Vec<usize>, String), actions: &mut Vec<Action>) {
    ui.add(Label::new(RichText::new(&question.question).strong()).wrap());
    for (index, option) in question.options.iter().enumerate() {
        let selected = chosen.contains(&index);
        let clicked = if question.multi_select {
            ui.checkbox(&mut selected.clone(), &option.label).clicked()
        } else {
            ui.radio(selected, &option.label).clicked()
        };
        if clicked && question.multi_select {
            if selected { chosen.retain(|known| *known != index) } else { chosen.push(index) }
        } else if clicked {
            *chosen = vec![index];
            text.clear();
        }
        if !option.description.is_empty() {
            ui.indent(index, |ui| {
                ui.add(Label::new(RichText::new(&option.description).small().color(MUTED)).wrap());
            });
        }
    }
    let field = ui.add(TextEdit::singleline(text).hint_text("Eigene Antwort").desired_width(f32::INFINITY));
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
    Frame::new().fill(INSET).corner_radius(CornerRadius::same(5)).inner_margin(Margin::same(6)).show(ui, |ui| {
        ScrollArea::vertical().max_height(max_height).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(Label::new(RichText::new(text).monospace().size(11.5)).wrap());
        });
    });
}

fn icon(ui: &mut Ui, text: &str, hint: &str) -> egui::Response {
    ui.add(Button::new(RichText::new(text).color(MUTED)).frame(false)).on_hover_text(hint)
}

fn state_text(state: State) -> (&'static str, Color32) {
    match state {
        State::Waiting => ("wartet", WAITING),
        State::Working => ("arbeitet", WORKING),
        State::Finished => ("fertig", FINISHED),
    }
}

fn age(ms: u64) -> String {
    match ms / 1000 {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h {} min", seconds / 3600, seconds / 60 % 60),
    }
}
