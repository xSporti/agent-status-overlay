//! Shows the overlay with made-up sessions, to check the look: `cargo run --example gallery -- <scene>`.
//! Scenes: permission, question, plan, status. Append `open` for the details of the working session, `solid` to see the window without blur,
//! `english` for the English texts (the sessions stay German) and a number for the distance from the right edge.

use agent_status_core::config::Config;
use agent_status_core::language::{self, Language};
use agent_status_core::protocol::Pending;
use agent_status_core::snapshot::{Card, State};
use agent_status_core::transcript::{Step, Subagent};
use agent_status_core::usage::{self, Usage};
use agent_status_overlay::theme;
use agent_status_overlay::view::{Action, View, WIDTH};
use agent_status_overlay::window::Window;
use eframe::egui::{self, ViewportBuilder, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::{Value, json};

struct Gallery {
    view: View,
    cards: Vec<Card>,
    window: Window,
    height: f32,
    /// Percent of the five hour limit.
    used: f32,
    /// Distance from the right edge, so that several scenes fit side by side.
    right: i32,
}

fn main() -> eframe::Result {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let cards = scene(arguments.first().map_or("permission", String::as_str));
    let used = if arguments.first().is_some_and(|scene| scene == "question") { 94.0 } else { 36.0 };
    // Shows the details of the working session.
    let open = arguments.iter().any(|argument| argument == "open");
    let solid = arguments.iter().any(|argument| argument == "solid");
    if arguments.iter().any(|argument| argument == "english") {
        language::set(Language::English);
    }
    let right = arguments.iter().find_map(|argument| argument.parse().ok()).unwrap_or(16);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([WIDTH, 60.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_resizable(false)
            .with_active(false)
            .with_always_on_top(),
        ..Default::default()
    };
    eframe::run_native(
        "agent-status gallery",
        options,
        Box::new(move |cc| {
            let RawWindowHandle::Win32(handle) = cc.window_handle()?.as_raw() else { return Err("no Win32 window".into()) };
            let window = Window::new(handle.hwnd.get());
            theme::fonts(&cc.egui_ctx);
            theme::style(&cc.egui_ctx);
            let mut view = View::new(!solid && window.blur(), solid);
            if let Some(card) = cards.iter().find(|card| open && card.state == State::Working) {
                view.open(&card.session_id);
            }
            Ok(Box::new(Gallery { view, cards, window, height: 0.0, used, right }))
        }),
    )
}

impl eframe::App for Gallery {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.window.is_ready() {
            self.window.show(&Config { right: self.right, ..Config::default() });
            ui.ctx().request_repaint();
        }
        let now = agent_status_core::now_ms();
        let window = |percent, minutes: u64| Some(usage::Window { percent, resets_at: Some(now + minutes * 60_000) });
        let usage = Usage { fetched_at: now, five_hour: window(self.used, 42), seven_day: window(78.0, 4000) };
        let (actions, height) = self.view.show(ui, &self.cards, Some(&usage), now);
        let height = height.ceil();
        if (height - self.height).abs() >= 1.0 {
            self.height = height;
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(WIDTH, height)));
        }
        for action in actions {
            match action {
                Action::Drag => ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag),
                Action::TakeKeyboard => self.window.take_keyboard(),
                Action::Quit => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                other => println!("{other:?}"),
            }
        }
    }
}

fn scene(name: &str) -> Vec<Card> {
    let working = card("Pipeline beschleunigen", State::Working, 95, None);
    match name {
        "question" => {
            let input = json!({"questions": [
                {"question": "Welche Datenbank?", "options": [
                    {"label": "SQLite", "description": "Eine Datei, kein Server"},
                    {"label": "Postgres", "description": "Für mehrere gleichzeitige Nutzer"}]},
                {"question": "Was soll mit rein?", "multiSelect": true, "options": [{"label": "Tests"}, {"label": "Doku"}]}]});
            vec![card("Backend aufsetzen", State::Waiting, 20, Some(("AskUserQuestion", input)))]
        }
        "plan" => {
            let input = json!({"plan": "# Plan\n1. Tokens anlegen\n2. Karten umbauen\n3. Tests laufen lassen"});
            vec![card("Neuer Look", State::Waiting, 200, Some(("ExitPlanMode", input))), working]
        }
        "status" => {
            let mut busy = working;
            busy.subagents = vec![Subagent {
                id: "a".into(),
                kind: "Explore".into(),
                description: "Aufrufe suchen".into(),
                step: Some("Sucht nach decide".into()),
            }];
            let mut finished = card("Ein ziemlich langer Titel, der nicht in die Zeile passt", State::Finished, 400, None);
            finished.text = Some("Release gebaut, alle 27 Tests sind grün.".into());
            let mut asking = card("Login mit zweitem Faktor", State::Done, 600, None);
            asking.question = Some("Soll ich mit Schritt 1 nach diesem Plan anfangen?".into());
            let mut old = card("Aktueller Plan", State::Done, 7200, None);
            old.question = Some("Soll ich Etappe 1 beginnen?".into());
            let mut done = card("Doku übersetzen", State::Done, 9000, None);
            done.text = Some("Alle Projekt-Dokumente sind jetzt deutsch und auf dem Branch docs/project-plan gepusht.".into());
            vec![card("Formular offen", State::Waiting, 40, None), busy, finished, asking, old, done]
        }
        _ => {
            let input = json!({"command": "cargo test --workspace", "description": "Tests ausführen"});
            vec![card("Login reparieren", State::Waiting, 12, Some(("Bash", input))), working]
        }
    }
}

fn card(title: &str, state: State, seconds: u64, request: Option<(&str, Value)>) -> Card {
    let pending = request.and_then(|(tool, input)| {
        let hook = json!({"hook_event_name": "PermissionRequest", "session_id": title, "tool_name": tool, "tool_input": input,
            "permission_suggestions": [{"type": "addRules", "behavior": "allow", "destination": "session",
                "rules": [{"toolName": tool}]}]});
        Pending::from_hook(1, &hook, 0)
    });
    Card {
        session_id: title.into(),
        title: title.into(),
        project: "beispiel".into(),
        cwd: r"C:\beispiel".into(),
        source: "VS Code".into(),
        state,
        fresh: seconds < 1800,
        context: Some(((seconds * 900 + 150_000).min(380_000), 400_000)),
        since_ms: seconds * 1000,
        waiting_for: None,
        prompt: Some("der Login wirft Leute nach einer Minute raus, finde den Grund und mach die Tests wieder grün".into()),
        text: Some("Der Fehler liegt im Token-Ablauf. Ich passe den Vergleich an und lasse danach die Tests laufen.".into()),
        question: None,
        action: (state == State::Working).then(|| "Bearbeitet auth.rs".into()),
        steps: [
            (4, false, "Bearbeitet auth.rs"),
            (31, false, "Liest token.rs"),
            (75, true, "Der Fehler liegt im Token-Ablauf. Ich passe den Vergleich an und lasse danach die Tests laufen."),
            (80, false, "Sucht nach expires_at"),
            (130, false, "Liest auth.rs"),
        ]
        .into_iter()
        .filter(|(_, said, _)| *said || state == State::Working)
        .map(|(ago, said, text)| Step { at_ms: Some(agent_status_core::now_ms() - ago * 1000), said, text: text.into() })
        .collect(),
        prompted_at: Some(agent_status_core::now_ms() - 140_000),
        subagents: Vec::new(),
        pending: pending.into_iter().collect(),
    }
}
