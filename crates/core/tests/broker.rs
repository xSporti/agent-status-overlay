use agent_status_core::broker::{Broker, ask, remote_decide, remote_list};
use agent_status_core::protocol::Decision;
use agent_status_core::registry::Session;
use serde_json::{Value, json};
use std::io::Write;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn pipe(name: &str) -> String {
    format!("agent-status-test-{}-{name}", std::process::id())
}

fn hook(pipe: &str, session: &str) -> JoinHandle<Option<Value>> {
    let input = json!({"hook_event_name":"PermissionRequest","session_id":session,"cwd":"c","tool_name":"Bash","tool_input":{"command":"ls"}});
    let pipe = pipe.to_owned();
    thread::spawn(move || ask(&pipe, input))
}

fn wait_for(broker: &Broker, count: usize) {
    let start = Instant::now();
    while broker.pending().len() != count {
        assert!(start.elapsed() < Duration::from_secs(5), "{} open, expected {count}", broker.pending().len());
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pipe_name_cannot_leave_the_local_pipes() {
    for name in [r"..\UNC\host\pipe\x", "../UNC/host/pipe/x"] {
        assert_eq!(remote_list(name).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
    }
}

#[test]
fn parallel_requests_get_their_own_answer() {
    let pipe = pipe("parallel");
    let broker = Broker::start(&pipe, false, || {}).unwrap();
    let hooks: Vec<_> = (0..12).map(|n| (n, hook(&pipe, &n.to_string()))).collect();
    wait_for(&broker, 12);
    thread::sleep(Duration::from_millis(1000)); // several heartbeats
    for request in broker.pending() {
        assert!(broker.decide(request.id, &Decision::Deny(request.session_id.clone())));
        assert!(!broker.decide(request.id, &Decision::Allow), "second click has no effect");
    }
    for (n, hook) in hooks {
        let output = hook.join().unwrap().unwrap();
        assert_eq!(output["hookSpecificOutput"]["decision"]["message"], n.to_string());
    }
}

#[test]
fn missing_broker_gives_no_opinion_quickly() {
    let start = Instant::now();
    assert_eq!(hook(&pipe("missing"), "s").join().unwrap(), None);
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn request_disappears_when_the_hook_dies() {
    let pipe = pipe("dead");
    let broker = Broker::start(&pipe, false, || {}).unwrap();
    let mut file = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\{pipe}")).unwrap();
    writeln!(file, "{}", json!({"op":"hook","input":{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash"}})).unwrap();
    wait_for(&broker, 1);
    drop(file);
    wait_for(&broker, 0);
}

#[test]
fn request_disappears_when_the_session_moves_on() {
    let pipe = pipe("reconcile");
    let broker = Broker::start(&pipe, false, || {}).unwrap();
    let hook = hook(&pipe, "s");
    wait_for(&broker, 1);
    let received = broker.pending()[0].received_ms;
    let reconcile = |status: &str, updated: u64| {
        let session =
            Session { session_id: "s".into(), status: Some(status.into()), status_updated_at: updated, ..Default::default() };
        broker.reconcile(&[session]);
        broker.pending().len()
    };
    assert_eq!(reconcile("busy", received - 500), 1, "registry lags behind the hook");
    assert_eq!(reconcile("waiting", received + 50), 1);
    assert_eq!(reconcile("busy", received + 900), 0);
    assert_eq!(broker.pending().len(), 0);
    assert_eq!(hook.join().unwrap(), None);
}

#[test]
fn overlay_pipe_refuses_remote_decisions() {
    let pipe = pipe("refuse");
    let broker = Broker::start(&pipe, false, || {}).unwrap();
    let hook = hook(&pipe, "s");
    wait_for(&broker, 1);
    let id = broker.pending()[0].id;
    assert!(remote_list(&pipe).is_err());
    assert!(!remote_decide(&pipe, id, Decision::Allow).unwrap());
    assert_eq!(broker.pending().len(), 1);
    assert!(broker.decide(id, &Decision::Allow));
    assert!(hook.join().unwrap().is_some());
}

#[test]
fn second_instance_is_rejected() {
    let pipe = pipe("twice");
    let _first = Broker::start(&pipe, false, || {}).unwrap();
    assert!(Broker::start(&pipe, false, || {}).is_err());
}
