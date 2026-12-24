use agent_status_core::protocol::Pending;
use agent_status_core::registry::{Session, is_alive};
use agent_status_core::snapshot::{Collector, Keep, State, state_of};
use agent_status_core::{now_ms, transcript, usage};
use serde_json::json;
use std::fs;

const FINISHED: u64 = 10 * 60_000;
const KEEP: Keep = Keep { finished_ms: FINISHED, done_ms: 3 * FINISHED, highlight_ms: 2 * FINISHED };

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
    let state = |s: &Session, pending| state_of(s, pending, now, KEEP);
    assert_eq!(state(&session("busy", 0, true), false), Some(State::Working));
    assert_eq!(state(&session("waiting", 0, true), false), Some(State::Waiting));
    assert_eq!(state(&session("idle", old + 1, true), false), Some(State::Finished));
    assert_eq!(state(&session("idle", old, true), false), Some(State::Done));
    assert_eq!(state(&session("idle", now - 3 * FINISHED, true), false), None);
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
    assert_eq!(activity.action.as_deref(), Some("x"));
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
    let cards = collector.cards(&sessions, &[request], now, KEEP);
    let order: Vec<_> = cards.iter().map(|card| (card.session_id.as_str(), card.state)).collect();
    assert_eq!(order, [("unknown", State::Waiting), ("work", State::Working), ("done", State::Finished)]);
    assert_eq!(cards[1].prompt.as_deref(), Some("los"));
    assert_eq!((cards[1].project.as_str(), cards[1].source.as_str()), ("proj", "VS Code"));
    let running: Vec<_> = cards[1].subagents.iter().map(|agent| agent.id.as_str()).collect();
    assert_eq!(running, ["agent-a"]);
}

fn assistant(text: &str) -> String {
    json!({"type":"assistant","message":{"content":[{"type":"text","text":text}]}}).to_string()
}

fn user(text: &str) -> String {
    json!({"type":"user","message":{"content":text}}).to_string()
}

#[test]
fn result_is_the_opening_and_the_closing_question_of_this_turn() {
    let answer = "## Stand\n\n**Fertig:** [view.rs](src/view.rs) nutzt `theme`.\n\n- Detail\n\nSoll ich committen?";
    let activity = transcript::parse(&[user("alt"), assistant("Alte Antwort?"), user("neu"), assistant(answer)].join("\n"));
    assert_eq!(activity.text.as_deref(), Some("Fertig: view.rs nutzt theme."));
    assert_eq!(activity.question.as_deref(), Some("Soll ich committen?"));
    assert_eq!((activity.prompt.as_deref(), activity.action), (Some("neu"), None));

    let started = transcript::parse(&[assistant("Alte Antwort?"), user("neu")].join("\n"));
    assert_eq!((started.text, started.question), (None, None), "nothing said in this turn yet");
    let stopped = transcript::parse(&[user("neu"), user("[Request interrupted by user]")].join("\n"));
    assert_eq!(stopped.text.as_deref(), Some("Von dir abgebrochen."));
}

#[test]
fn steps_of_this_turn_are_kept_newest_first() {
    let row = |time: &str, block: serde_json::Value| {
        json!({"type":"assistant","timestamp":time,"message":{"content":[block]}}).to_string()
    };
    let read = |time: &str, file: &str| row(time, json!({"type":"tool_use","name":"Read","input":{"file_path":file}}));
    let prompt = json!({"type":"user","timestamp":"1970-01-01T00:00:01.000Z","message":{"content":"neu"}}).to_string();
    let mut rows = vec![read("1970-01-01T00:00:00.000Z", "alt.rs"), prompt];
    rows.push(row("1970-01-01T00:00:02.500Z", json!({"type":"text","text":"Ich lese."})));
    rows.extend([read("1970-01-01T00:00:03.000Z", "a.rs"), read("1970-01-01T00:00:04.000Z", "a.rs")]);
    let activity = transcript::parse(&rows.join("\n"));
    let steps: Vec<_> = activity.steps.iter().map(|step| (step.at_ms, step.said, step.text.as_str())).collect();
    assert_eq!(steps, [(Some(4000), false, "Liest a.rs"), (Some(2000), true, "Ich lese.")]);
    assert_eq!(activity.prompted_at, Some(1000));

    rows.extend((0..20).map(|index| read("1970-01-01T00:00:05.000Z", &format!("{index}.rs"))));
    let activity = transcript::parse(&rows.join("\n"));
    assert_eq!((activity.steps.len(), activity.steps[0].text.as_str()), (8, "Liest 19.rs"));
    assert_eq!(activity.text.as_deref(), Some("Ich lese."), "found beyond the kept steps");
}

#[test]
fn tool_calls_are_told_in_words() {
    let action = |name, input| transcript::tool_action(name, &input);
    assert_eq!(action("Read", json!({"file_path":"C:\\a\\theme.rs"})), "Liest theme.rs");
    assert_eq!(action("Bash", json!({"command":"ls"})), "Führt aus: ls");
    assert_eq!(action("mcp__docs__find", json!({})), "Nutzt docs: find");
    assert_eq!(action("Neu", json!({"query":"x"})), "Neu: x");
}

#[test]
fn done_sessions_survive_closing_and_restart_until_cleared_or_resumed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("history.json");
    let now = 100 * 60_000;
    let start = || Collector::with_liveness(root.to_owned(), |_| true).with_history(file.clone());
    fs::create_dir_all(root.join("projects/p")).unwrap();
    fs::write(root.join("projects/p/s.jsonl"), [user("los"), assistant("Gebaut.")].join("\n")).unwrap();
    let idle = session("idle", now, true);
    let states = |collector: &mut Collector, sessions: &[Session], now| {
        let cards = collector.cards(sessions, &[], now, KEEP);
        cards.iter().map(|card| (card.state, card.text.clone().unwrap_or_default())).collect::<Vec<_>>()
    };

    assert_eq!(states(&mut start(), std::slice::from_ref(&idle), now), [(State::Finished, "Gebaut.".into())]);
    let mut collector = start();
    let later = now + FINISHED;
    assert_eq!(states(&mut collector, &[], later), [(State::Done, "Gebaut.".into())], "closed, overlay restarted");
    collector.clear_done(later, KEEP);
    assert_eq!(states(&mut start(), &[idle], later), [], "cleared, though the session is still open");
    let again = session("idle", later, true);
    assert_eq!(states(&mut start(), &[again], later).len(), 1, "finished once more");
    assert_eq!(states(&mut start(), &[session("busy", later, true)], later)[0].0, State::Working);
    assert_eq!(states(&mut start(), &[], later), [], "resumed, so no longer done");
}

#[test]
fn questions_need_the_user_only_while_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("projects/p")).unwrap();
    let mut answer: serde_json::Value = serde_json::from_str(&assistant("Fertig.\n\nWeiter?")).unwrap();
    answer["message"]["model"] = json!("m");
    answer["message"]["usage"] = json!({"input_tokens":2,"cache_read_input_tokens":90_000,"cache_creation_input_tokens":8,"output_tokens":7});
    fs::write(root.join("projects/p/s.jsonl"), [user("los"), answer.to_string()].join("\n")).unwrap();
    let mut collector = Collector::with_liveness(root.to_owned(), |_| true);
    let start = 100 * 60_000;
    let mut card = |now| collector.cards(&[session("idle", start, true)], &[], now, KEEP).remove(0);
    assert!(card(start).needs_user());
    assert_eq!(card(start).context, Some((90_010, 400_000)));
    let old = card(start + 2 * FINISHED);
    assert!(!old.needs_user() && old.question.is_some(), "still there, but no longer highlighted");
    fs::write(root.join("settings.json"), r#"{"modelSettings":{"m":{"autoCompactWindow":1000000}}}"#).unwrap();
    assert_eq!(card(start).context, Some((90_010, 1_000_000)));
}

#[test]
fn limits_are_read_from_claudes_cache() {
    let state = |time: &str| {
        json!({"cachedUsageUtilization":{"fetchedAtMs":5,"utilization":{
            "five_hour":{"utilization":69,"resets_at":time},"seven_day":null}}})
    };
    let resets = |time: &str| usage::parse(&state(time)).unwrap().five_hour.unwrap().resets_at;
    let usage = usage::parse(&state("2026-12-23T19:10:00+00:00")).unwrap();
    assert_eq!((usage.fetched_at, usage.five_hour.unwrap().percent, usage.seven_day), (5, 69.0, None));
    assert_eq!(resets("2026-12-23T19:10:00+00:00"), Some(1_798_053_000_000));
    assert_eq!(resets("2026-12-23T20:10:00.5+01:00"), Some(1_798_053_000_000));
    assert_eq!(resets("2024-02-29T00:00:00Z"), Some(1_709_164_800_000));
    assert_eq!(resets("bald"), None);
    assert_eq!(usage::parse(&json!({})), None);
    assert!(usage::was_free(r#"{"num_turns":0}"#) && !usage::was_free(r#"{"num_turns":1}"#));
}
