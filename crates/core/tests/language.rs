//! Alone in its file, because the language counts for the whole process.

use agent_status_core::config::Config;
use agent_status_core::language::{self, Language};
use agent_status_core::protocol::suggestion_label;
use agent_status_core::registry::Session;
use agent_status_core::snapshot::{Collector, Keep};
use serde_json::json;
use std::fs;

#[test]
fn switching_rewords_known_steps() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("projects/p")).unwrap();
    let rows = [
        json!({"type":"user","message":{"content":"los"}}),
        json!({"type":"assistant","message":{"content":[{"type":"text","text":"Gebaut."}]}}),
        json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"a.rs"}}]}}),
    ];
    let transcript = root.join("projects/p/s.jsonl");
    fs::write(&transcript, rows.map(|row| row.to_string()).join("\n")).unwrap();
    let idle = Session { pid: 1, session_id: "s".into(), status: Some("idle".into()), status_updated_at: 1, prompted_at: Some(1), ..Default::default() };
    let keep = Keep { finished_ms: 1000, done_ms: 1000, highlight_ms: 1000 };
    let mut collector = Collector::with_liveness(root.to_owned(), |_| true);
    assert_eq!(collector.cards(&[idle], &[], 2, keep)[0].steps[0].text, "Liest a.rs");

    language::set(Language::English);
    collector.retell();
    let card = collector.cards(&[], &[], 2, keep).remove(0);
    assert_eq!((card.steps[0].text.as_str(), card.text.as_deref()), ("Reading a.rs", Some("Gebaut.")), "closed, but reworded");
    assert_eq!(suggestion_label(&json!({"type":"setMode","mode":"plan","destination":"session"})), "Mode: plan [this session only]");

    fs::remove_file(transcript).unwrap();
    language::set(Language::German);
    collector.retell();
    assert_eq!(collector.cards(&[], &[], 2, keep)[0].steps[0].text, "Reading a.rs", "kept without a transcript");
}

#[test]
fn config_without_a_language_follows_windows() {
    let read = |text: &str| serde_json::from_str::<Config>(text).unwrap().language;
    assert_eq!(read(r#"{"sound":false}"#), None);
    assert_eq!(read(r#"{"language":"en"}"#), Some(Language::English));
}
