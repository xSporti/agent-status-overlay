use agent_status_core::install::{apply, merge};
use agent_status_core::protocol::{Decision, Kind, Pending, suggestion_label};
use serde_json::{Value, json};

fn request(tool: &str, input: Value) -> Pending {
    let hook = json!({"hook_event_name":"PermissionRequest","session_id":"s","cwd":"c","tool_name":tool,"tool_input":input,
        "permission_suggestions":[
            {"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"ls"}],"behavior":"allow","destination":"localSettings"},
            {"type":"addRules","rules":[{"toolName":"Read"}],"behavior":"allow","destination":"userSettings"},
            {"type":"setMode","mode":"acceptEdits","destination":"session"}]});
    Pending::from_hook(1, &hook, 0).unwrap()
}

fn decision(request: &Pending, decision: Decision) -> Value {
    let output = request.hook_output(&decision).unwrap();
    assert_eq!(output["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
    output["hookSpecificOutput"]["decision"].clone()
}

#[test]
fn permission_decisions() {
    let request = request("Bash", json!({"command":"ls"}));
    assert_eq!(decision(&request, Decision::Allow), json!({"behavior":"allow"}));
    assert_eq!(decision(&request, Decision::Deny("nein".into())), json!({"behavior":"deny","message":"nein"}));
    let always = decision(&request, Decision::AllowAlways(0));
    assert_eq!(always["updatedPermissions"], json!([request.suggestions[0]]), "only the chosen one");
    assert_eq!(request.hook_output(&Decision::AllowAlways(9)), None);
    assert_eq!(request.hook_output(&Decision::Answer(vec![])), None);
}

#[test]
fn plan_approval_echoes_the_input() {
    let request = request("ExitPlanMode", json!({"plan":"# P","planFilePath":"p.md"}));
    assert_eq!(request.kind(), Kind::Plan("# P".into()));
    assert_eq!(decision(&request, Decision::Allow)["updatedInput"], request.tool_input);
    assert_eq!(decision(&request, Decision::Deny("x".into())), json!({"behavior":"deny","message":"x"}));
}

#[test]
fn question_needs_a_complete_answer() {
    let input = json!({"questions":[{"question":"A?","header":"h","options":[{"label":"x","description":""}],"multiSelect":false},
        {"question":"B?","options":[],"multiSelect":true}]});
    let request = request("AskUserQuestion", input.clone());
    assert!(matches!(request.kind(), Kind::Question(q) if q.len() == 2 && q[1].multi_select));
    let answer = |b: &str| Decision::Answer(vec![("A?".into(), "x".into()), ("B?".into(), b.into())]);
    assert_eq!(request.hook_output(&Decision::Allow), None);
    assert_eq!(request.hook_output(&answer(" ")), None);
    let updated = decision(&request, answer("y, z"))["updatedInput"].clone();
    assert_eq!(updated["questions"], input["questions"]);
    assert_eq!(updated["answers"], json!({"A?":"x","B?":"y, z"}));
}

#[test]
fn labels_name_the_exact_rule_and_scope() {
    let request = request("Bash", json!({}));
    let labels: Vec<_> = request.suggestions.iter().map(suggestion_label).collect();
    assert_eq!(labels, ["allow: Bash(ls) [Projekt, lokal]", "allow: Read (alles) [alle Projekte]", "Modus: acceptEdits [nur diese Sitzung]"]);
}

#[test]
fn install_keeps_foreign_settings_and_is_reversible() {
    let original = json!({"z":1,"hooks":{"Stop":[{"hooks":[]}],"PermissionRequest":[{"matcher":"Bash","hooks":[{"type":"command","command":"other.exe"}]}]},"a":2});
    let first = merge(original.clone(), Some("C:/old/agent-status.exe")).unwrap();
    let second = merge(first, Some("C:/new/agent-status.exe")).unwrap();
    let groups = second["hooks"]["PermissionRequest"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "reinstall replaces the old entry");
    assert_eq!(groups[1]["hooks"][0]["command"], "C:/new/agent-status.exe");
    let removed = merge(second, None).unwrap();
    assert_eq!(removed.to_string(), original.to_string(), "order is kept too");
    assert_eq!(merge(merge(json!({"a":1}), Some("agent-status.exe")).unwrap(), None).unwrap(), json!({"a":1}));
    assert!(merge(json!({"hooks":[]}), Some("agent-status.exe")).is_err());
}

#[test]
fn install_writes_a_backup_and_never_touches_invalid_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, r#"{"a":1}"#).unwrap();
    let backup = apply(&path, Some("agent-status.exe")).unwrap().unwrap();
    assert_eq!(std::fs::read_to_string(backup).unwrap(), r#"{"a":1}"#);
    assert_eq!(apply(&path, Some("agent-status.exe")).unwrap(), None);
    std::fs::write(&path, "{ kaputt").unwrap();
    assert!(apply(&path, Some("agent-status.exe")).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ kaputt");
}

#[test]
fn explanation_never_hides_a_field() {
    let explained = |tool: &str, input: serde_json::Value| {
        let hook = json!({"hook_event_name":"PermissionRequest","session_id":"s","tool_name":tool,"tool_input":input});
        Pending::from_hook(1, &hook, 0).unwrap().explained()
    };
    assert_eq!(explained("Bash", json!({"command":"ls","description":"Liste"})), (Some("Liste".into()), "ls".into()));
    let more = json!({"command":"ls","description":"Liste","dangerouslyDisableSandbox":true});
    assert_eq!(explained("Bash", more), (Some("Liste".into()), "command: ls\ndangerouslyDisableSandbox: true".into()));
    assert_eq!(explained("Bash", json!({"command":"ls","description":7})).1, "command: ls\ndescription: 7");
    assert_eq!(explained("Agent", json!({"description":"a","prompt":"b"})), (None, "description: a\nprompt: b".into()));
}
