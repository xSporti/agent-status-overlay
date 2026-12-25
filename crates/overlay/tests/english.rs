//! Alone in its file, because the language counts for the whole process.

use agent_status_core::language::{self, Language};
use agent_status_core::protocol::Pending;
use agent_status_core::snapshot::{Card, State};
use agent_status_core::usage::{Usage, Window};
use agent_status_overlay::theme::style;
use agent_status_overlay::view::{View, WIDTH};
use egui_kittest::{Harness, kittest::Queryable};
use serde_json::json;

#[test]
fn view_is_shown_in_english() {
    language::set(Language::English);
    let hook = json!({"hook_event_name":"PermissionRequest","session_id":"s","cwd":"c","tool_name":"Bash","tool_input":{"command":"ls"}});
    let card = Card {
        session_id: "s".into(),
        title: "Title".into(),
        project: "proj".into(),
        cwd: "c".into(),
        source: "CLI".into(),
        state: State::Waiting,
        fresh: true,
        context: Some((380_000, 400_000)),
        since_ms: 0,
        waiting_for: None,
        prompt: Some("go".into()),
        text: None,
        question: None,
        action: None,
        steps: vec![],
        prompted_at: None,
        subagents: vec![],
        pending: vec![Pending::from_hook(1, &hook, 0).unwrap()],
    };
    let usage = Usage { fetched_at: 0, five_hour: Some(Window { percent: 69.0, resets_at: None }), seven_day: None };
    let mut view = View::default();
    view.open("s");
    let mut harness = Harness::builder().with_size([WIDTH, 900.0]).build_ui(move |ui| {
        style(ui.ctx());
        view.show(ui, std::slice::from_ref(&card), Some(&usage), 10_000);
    });
    harness.run_steps(3);
    for label in ["Allow Bash?", "Allow", "Deny", "1 waiting", "5-hour limit 69%", "You: go", "Context 95%", "waiting · proj · CLI"] {
        harness.get_by_label(label);
    }
}
