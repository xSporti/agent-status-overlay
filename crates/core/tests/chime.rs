use agent_status_core::chime::{Chime, Watch};
use agent_status_core::protocol::Pending;
use agent_status_core::snapshot::{Card, State};
use serde_json::json;

fn card(state: State, requests: &[u64]) -> Card {
    let hook = json!({"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{}});
    Card {
        session_id: "s".into(),
        title: String::new(),
        project: String::new(),
        cwd: String::new(),
        source: "CLI".into(),
        state,
        fresh: true,
        since_ms: 0,
        context: None,
        waiting_for: None,
        prompt: None,
        text: None,
        question: None,
        action: None,
        steps: vec![],
        prompted_at: None,
        subagents: vec![],
        pending: requests.iter().map(|id| Pending::from_hook(*id, &hook, 0).unwrap()).collect(),
    }
}

#[test]
fn each_news_sounds_once() {
    let mut watch = Watch::default();
    let mut look = |card: Card| watch.look(&[card]);
    assert_eq!(look(card(State::Waiting, &[])), None, "silent at the start");
    assert_eq!(look(card(State::Working, &[])), None);
    assert_eq!(look(card(State::Waiting, &[])), Some(Chime::NeedsUser));
    assert_eq!(look(card(State::Waiting, &[1])), None, "the request behind the same wait");
    assert_eq!(look(card(State::Waiting, &[1])), None);
    assert_eq!(look(card(State::Waiting, &[1, 2])), Some(Chime::NeedsUser), "a further request");
    assert_eq!(look(card(State::Waiting, &[2])), None, "one answered");
    assert_eq!(look(card(State::Working, &[])), None);
    assert_eq!(look(card(State::Done, &[])), Some(Chime::Finished), "also without a full card");
    assert_eq!(look(card(State::Done, &[])), None);
}

#[test]
fn a_closing_question_counts_as_input_and_scripts_stay_silent() {
    let mut watch = Watch::default();
    let asking = || Card { question: Some("Weiter?".into()), ..card(State::Finished, &[]) };
    watch.look(&[card(State::Working, &[])]);
    assert_eq!(watch.look(&[asking()]), Some(Chime::NeedsUser));
    assert_eq!(watch.look(&[Card { fresh: false, ..asking() }]), None, "fading is no news");

    let script = |state| Card { source: "SDK".into(), ..card(state, &[]) };
    watch.look(&[script(State::Working)]);
    assert_eq!(watch.look(&[script(State::Finished)]), None);
}
