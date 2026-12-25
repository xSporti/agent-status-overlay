//! Named pipe between hook processes and the overlay.
//!
//! One JSON line per message. While a request is open the broker sends blank
//! lines as heartbeat. A failed write means the hook is gone, for example
//! because the user answered in VS Code.

use crate::language::tr;
use crate::now_ms;
use crate::owner;
use crate::protocol::{Decision, Pending};
use crate::registry::Session;
use interprocess::local_socket::{GenericNamespaced, ListenerOptions, Stream, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const HEARTBEAT: Duration = Duration::from_millis(400);
const MAX_MESSAGE: u64 = 16 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Message {
    Hook { input: Value },
    /// Test mode only, see `Broker::start`.
    List,
    /// Test mode only, see `Broker::start`.
    Decide { id: u64, decision: Decision },
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    open: Vec<(Pending, Sender<Value>)>,
}

type Notify = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Broker {
    inner: Arc<Mutex<Inner>>,
    notify: Notify,
}

pub fn default_pipe() -> String {
    std::env::var("AGENT_STATUS_PIPE")
        .unwrap_or_else(|_| format!("agent-status-{}", std::env::var("USERNAME").unwrap_or_default()))
}

impl Broker {
    /// Fails if another instance owns the pipe.
    ///
    /// `remote_control` lets pipe clients list and decide requests. Only the test
    /// mode may set it: otherwise an agent could approve itself from its shell.
    pub fn start(pipe: &str, remote_control: bool, notify: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let listener = ListenerOptions::new().name(pipe.to_ns_name::<GenericNamespaced>()?).create_sync()?;
        let broker = Self { inner: Arc::default(), notify: Arc::new(notify) };
        let server = broker.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let broker = server.clone();
                std::thread::spawn(move || broker.serve(stream, remote_control));
            }
        });
        Ok(broker)
    }

    pub fn pending(&self) -> Vec<Pending> {
        self.lock().open.iter().map(|(pending, _)| pending.clone()).collect()
    }

    /// False if the request is gone or the decision does not fit it.
    pub fn decide(&self, id: u64, decision: &Decision) -> bool {
        let mut inner = self.lock();
        let Some(index) = inner.open.iter().position(|(pending, _)| pending.id == id) else { return false };
        let Some(output) = inner.open[index].0.hook_output(decision) else { return false };
        let (_, reply) = inner.open.remove(index);
        drop(inner);
        (self.notify)();
        reply.send(output).is_ok()
    }

    /// Drops requests answered elsewhere. Claude does not stop the hook then, but the
    /// session leaves "waiting" once none of its requests is open. An older timestamp
    /// only means that the registry has not caught up with the new request yet.
    pub fn reconcile(&self, sessions: &[Session]) {
        self.lock().open.retain(|(pending, _)| {
            !sessions.iter().any(|session| {
                session.session_id == pending.session_id
                    && session.status.as_deref() != Some("waiting")
                    && session.status_updated_at > pending.received_ms
            })
        });
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn serve(&self, stream: Stream, remote_control: bool) {
        let mut line = String::new();
        if BufReader::new((&stream).take(MAX_MESSAGE)).read_line(&mut line).is_err() {
            return;
        }
        let reply = match serde_json::from_str(&line) {
            Ok(Message::Hook { input }) => return self.hold(&stream, &input),
            Ok(Message::List) if remote_control => json!(self.pending()),
            Ok(Message::Decide { id, decision }) if remote_control => json!(self.decide(id, &decision)),
            _ => json!({"error": "refused"}),
        };
        let _ = writeln!(&stream, "{reply}");
    }

    fn hold(&self, mut stream: &Stream, input: &Value) {
        let Some((id, answer)) = self.open(input) else { return };
        loop {
            match answer.recv_timeout(HEARTBEAT) {
                Ok(output) => {
                    let _ = writeln!(stream, "{output}");
                    return;
                }
                Err(RecvTimeoutError::Timeout) if stream.write_all(b"\n").is_ok() => {}
                Err(_) => break,
            }
        }
        self.lock().open.retain(|(pending, _)| pending.id != id);
        (self.notify)();
    }

    fn open(&self, input: &Value) -> Option<(u64, Receiver<Value>)> {
        let (sender, receiver) = channel();
        let mut inner = self.lock();
        inner.next_id += 1;
        let id = inner.next_id;
        inner.open.push((Pending::from_hook(id, input, now_ms())?, sender));
        drop(inner);
        (self.notify)();
        Some((id, receiver))
    }
}

/// Whoever answers here approves commands. So the pipe must be local and must not belong to
/// another user, who could take the name while no overlay is running.
fn connect(pipe: &str) -> io::Result<File> {
    const ERROR_PIPE_BUSY: i32 = 231;
    /// The other side may see who we are, but not act in our name.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    // Separators could lead out of the local pipe folder, even to another computer.
    if pipe.contains(['\\', '/']) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, tr("ungültiger Pipe-Name", "invalid pipe name")));
    }
    let path = format!(r"\\.\pipe\{pipe}");
    let mut tries = 0;
    loop {
        match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(&path) {
            Ok(file) if !owner::is_trusted(&file) => {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, tr("Pipe gehört einem anderen Nutzer", "Pipe belongs to another user")));
            }
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 40 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

fn exchange(pipe: &str, message: &Message) -> io::Result<Option<Value>> {
    let mut file = connect(pipe)?;
    file.write_all(format!("{}\n", serde_json::to_string(message)?).as_bytes())?;
    for line in BufReader::new(file).lines() {
        let line = line?;
        if !line.is_empty() {
            return Ok(Some(serde_json::from_str(&line)?));
        }
    }
    Ok(None)
}

/// Runs in the hook process: waits for the user's decision. None means "no opinion".
pub fn ask(pipe: &str, input: Value) -> Option<Value> {
    exchange(pipe, &Message::Hook { input }).ok().flatten().filter(|reply| reply["hookSpecificOutput"].is_object())
}

pub fn remote_list(pipe: &str) -> io::Result<Vec<Pending>> {
    let reply = exchange(pipe, &Message::List)?.unwrap_or_default();
    serde_json::from_value(reply).map_err(io::Error::other)
}

pub fn remote_decide(pipe: &str, id: u64, decision: Decision) -> io::Result<bool> {
    Ok(exchange(pipe, &Message::Decide { id, decision })? == Some(json!(true)))
}
