use agent_status_core::protocol::Pending;
use agent_status_core::registry::{Session, is_alive};
use agent_status_core::snapshot::{Collector, State, state_of};
use agent_status_core::{now_ms, transcript};
use serde_json::json;
use std::fs;

const FINISHED: u64 = 10 * 60_000;

fn session(status: &str, updated: u64, prompted: bool) -> Session {
    Session {
        pid: 1,
        session_id: "s".into(),
        status: Some(status.into()),
        status_updated_at: updated,
        prompted_at: prompted.then_some(1),
        ..Default::default()
    }
}

#[test]
fn only_active_and_recently_finished_sessions_are_shown() {
    let now = 100 * 60_000;
    let old = now - FINISHED;
    let state = |s: &Session, pending| state_of(s, pending, now, FINISHED);
    assert_eq!(state(&session("busy", 0, true), false), Some(State::Working));
    assert_eq!(state(&session("waiting", 0, true), false), Some(State::Waiting));
    assert_eq!(state(&session("idle", old + 1, true), false), Some(State::Finished));
    assert_eq!(state(&session("idle", old, true), false), None);
    assert_eq!(state(&session("idle", now, false), false), None, "opened but never prompted");
    assert_eq!(state(&session("idle", 0, true), true), Some(State::Waiting), "a request always shows");
}

#[test]
fn liveness_detects_dead_and_reused_pids() {
    let mut own = Session { pid: std::process::id(), session_id: "s".into(), ..Default::default() };
    assert!(is_alive(&own));
    own.proc_start = Some("1".into());
    assert!(!is_alive(&own), "same pid, other process");
    assert!(!is_alive(&Session { pid: 3, ..Default::default() }));
}

#[test]
fn transcript_skips_broken_lines_meta_and_tool_results() {
    let tail = [
        r#"cut off"}"#.to_owned(),
        json!({"type":"user","message":{"content":"baue  das\nTool"}}).to_string(),
        json!({"type":"user","isMeta":true,"message":{"content":"meta"}}).to_string(),
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"cargo test","description":"x"}}]}}).to_string(),
        json!({"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}).to_string(),
        json!({"type":"user","message":{"content":"<system-reminder>x"}}).to_string(),
        r#"{"type":"assist"#.to_owned(),
    ]
    .join("\n");
    let activity = transcript::parse(&tail);
    assert_eq!(activity.prompt.as_deref(), Some("baue das Tool"));
    assert_eq!(activity.step.as_deref(), Some("Bash: cargo test"));
}

#[test]
fn cards_combine_registry_transcript_subagents_and_requests() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let now = now_ms();
    fs::create_dir_all(root.join("sessions")).unwrap();
    fs::write(root.join("sessions/broken.json"), "{").unwrap();
    for (pid, id, status) in [(11, "work", "busy"), (12, "done", "idle")] {
        let entry = json!({"pid":pid,"sessionId":id,"cwd":"C:\\x\\proj","name":id,"entrypoint":"claude-vscode",
            "status":status,"statusUpdatedAt":now,"promptedAt":now,"future":[1]});
        fs::write(root.join(format!("sessions/{pid}.json")), entry.to_string()).unwrap();
    }
    let agents = root.join("projects/p/work/subagents");
    fs::create_dir_all(&agents).unwrap();
    fs::write(root.join("projects/p/work.jsonl"), json!({"type":"last-prompt","lastPrompt":"los"}).to_string()).unwrap();
    for (id, finished) in [("agent-a", false), ("agent-b", true)] {
        let meta = json!({"agentType":"Explore","description":id,"finished":finished});
        fs::write(agents.join(format!("{id}.meta.json")), meta.to_string()).unwrap();
        fs::write(agents.join(format!("{id}.jsonl")), "").unwrap();
    }
    let input = json!({"hook_event_name":"PermissionRequest","session_id":"unknown","cwd":"C:\\y\\other",
        "tool_name":"Bash","tool_input":{"command":"ls"}});
    let request = Pending::from_hook(1, &input, now).unwrap();

    let mut collector = Collector::with_liveness(root.to_owned(), |_| true);
    let sessions = collector.sessions();
    let cards = collector.cards(&sessions, &[request], now, FINISHED);
    let order: Vec<_> = cards.iter().map(|card| (card.session_id.as_str(), card.state)).collect();
    assert_eq!(order, [("unknown", State::Waiting), ("work", State::Working), ("done", State::Finished)]);
    assert_eq!(cards[1].prompt.as_deref(), Some("los"));
    assert_eq!((cards[1].project.as_str(), cards[1].source), ("proj", "VS Code"));
    let running: Vec<_> = cards[1].subagents.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(running, ["agent-a"]);
}
