//! Scripted runtimes for the tests. Each listens on a local TCP port, accepts any number of
//! connections, and answers each request by its type after the script's delay; a type that the
//! script does not answer is refused. Nothing here reaches the network.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde_json::{json, Value};

/// How a scripted runtime answers one request type.
#[derive(Debug, Clone)]
pub(crate) enum Reply {
    /// A successful answer with this result.
    Result(Value),
    /// A refusal with this error code.
    Refuse(&'static str),
    /// This line, which need not be a control response.
    Raw(&'static str),
    /// No answer at all.
    Silent,
}

/// What a scripted runtime answers.
#[derive(Debug, Clone, Default)]
pub(crate) struct Script {
    replies: BTreeMap<String, Reply>,
    /// Per request type: the replies given in turn, the last one again once they run out (see
    /// [`Script::answer_in_turn`]), and how many requests of each type were answered so far, over
    /// every connection.
    in_turn: BTreeMap<String, Vec<Reply>>,
    served: Arc<Mutex<BTreeMap<String, usize>>>,
    delay: Duration,
    /// Per request type: how long the answer is held, and the number of keep-alive spaces sent
    /// meanwhile (see [`Script::trickled`]).
    trickles: BTreeMap<String, (Duration, u32)>,
    /// Whether the runtime treats this client as an untrusted remote plain-TCP one, so that a secret
    /// over it is refused, as the real runtime does off the loopback (specification 11 §6.9.7). The
    /// fake listens on the loopback, so a script that needs the refusal sets this.
    untrusted_channel: bool,
}

impl Script {
    /// A running runtime that answers every request of the gather.
    pub(crate) fn running() -> Self {
        Self::default()
            .answer("status", Reply::Result(json!({"state": "running"})))
            .answer(
                "fleet.topology",
                Reply::Result(json!({"schema_version": 4, "hosts": [], "links": [], "shared": [], "external": []})),
            )
            .answer(
                "connectors.status",
                Reply::Result(json!({"schema_version": 1, "connectors": []})),
            )
            .answer("comm.capabilities", Reply::Result(json!({"services": []})))
            .answer("comm.schema", Reply::Result(json!({"protocols": []})))
            .answer("events.tail", Reply::Result(json!({"events": []})))
    }

    /// The script, with `reply` for requests of type `kind`.
    #[must_use]
    pub(crate) fn answer(mut self, kind: &str, reply: Reply) -> Self {
        self.replies.insert(kind.to_string(), reply);
        self
    }

    /// The script, with `replies` for the requests of type `kind` in turn: the first request gets
    /// the first, the next the second, and once they run out each further request the last.
    #[must_use]
    pub(crate) fn answer_in_turn(mut self, kind: &str, replies: Vec<Reply>) -> Self {
        self.in_turn.insert(kind.to_string(), replies);
        self
    }

    /// The reply to the next request of type `kind`: its next reply in turn, else its one reply.
    fn reply(&self, kind: &str) -> Option<Reply> {
        let Some(replies) = self.in_turn.get(kind) else {
            return self.replies.get(kind).cloned();
        };
        let mut served = self.served.lock().unwrap_or_else(PoisonError::into_inner);
        let index = served.entry(kind.to_string()).or_insert(0);
        let reply = replies.get(*index).or(replies.last()).cloned();
        *index += 1;
        reply
    }

    /// The script, waiting `delay` before each answer.
    #[must_use]
    pub(crate) fn delayed(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// The script, answering requests of type `kind` after `interval * count`. Before its answer
    /// the runtime sends a space every `interval`, as a slow runtime keeps its connection alive:
    /// the client's per-read timeout is never reached, while the answer comes `interval * count`
    /// later.
    #[must_use]
    pub(crate) fn trickled(mut self, kind: &str, interval: Duration, count: u32) -> Self {
        self.trickles.insert(kind.to_string(), (interval, count));
        self
    }

    /// The script of a runtime that sees this client as an untrusted remote plain-TCP one, so that
    /// the secrets of a communication request are refused, as the real runtime does off the
    /// loopback (specification 11 §6.9.7).
    #[must_use]
    pub(crate) fn untrusted_channel(mut self) -> Self {
        self.untrusted_channel = true;
        self
    }
}

/// A running scripted runtime. It stops listening when dropped.
pub(crate) struct FakeRuntime {
    /// Its control endpoint, `tcp://127.0.0.1:<port>`.
    pub(crate) endpoint: String,
    seen: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
}

impl FakeRuntime {
    /// Starts a runtime that answers by `script`.
    pub(crate) fn start(script: Script) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a local port");
        listener
            .set_nonblocking(true)
            .expect("a listener that can stop");
        let endpoint = format!("tcp://{}", listener.local_addr().expect("local address"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let server = {
            let seen = Arc::clone(&seen);
            let stop = Arc::clone(&stop);
            thread::spawn(move || accept(&listener, &script, &seen, &stop))
        };
        Self {
            endpoint,
            seen,
            stop,
            server: Some(server),
        }
    }

    /// The requests that arrived so far.
    pub(crate) fn requests(&self) -> Vec<Value> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// How many requests of type `kind` arrived so far.
    pub(crate) fn count(&self, kind: &str) -> usize {
        self.requests()
            .iter()
            .filter(|request| request["type"] == kind)
            .count()
    }
}

impl Drop for FakeRuntime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

fn accept(
    listener: &TcpListener,
    script: &Script,
    seen: &Arc<Mutex<Vec<Value>>>,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                // The accepted stream must block, whatever it inherits from the listener.
                if stream.set_nonblocking(false).is_ok() {
                    let script = script.clone();
                    let seen = Arc::clone(seen);
                    thread::spawn(move || serve(stream, &script, &seen));
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(_) => return,
        }
    }
}

fn serve(stream: TcpStream, script: &Script, seen: &Mutex<Vec<Value>>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
        let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        line.clear();
        let kind = request["type"].as_str().unwrap_or_default().to_string();
        let id = request["id"].clone();
        seen.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request.clone());
        thread::sleep(script.delay);
        let answer = match script.reply(&kind) {
            Some(Reply::Result(result)) => {
                json!({"id": id, "ok": true, "result": result}).to_string()
            }
            Some(Reply::Refuse(code)) => {
                json!({"id": id, "ok": false, "error": code.replace('_', " "), "error_code": code})
                    .to_string()
            }
            Some(Reply::Raw(text)) => text.to_string(),
            Some(Reply::Silent) => continue,
            // A `comm.apply` answers as the real runtime does, unless the script overrode it.
            None if kind == "comm.apply" => {
                json!({"id": id, "ok": true, "result": comm_apply_answer(&request, script.untrusted_channel)}).to_string()
            }
            // A `comm.test` answers as the real runtime does for its network-free branches, unless
            // the script overrode it.
            None if kind == "comm.test" => {
                json!({"id": id, "ok": true, "result": comm_test_answer(&request, script.untrusted_channel)}).to_string()
            }
            None => json!({"id": id, "ok": false, "error": format!("unsupported request {kind}")})
                .to_string(),
        };
        if let Some((interval, count)) = script.trickles.get(&kind).copied() {
            for _ in 0..count {
                thread::sleep(interval);
                if writer
                    .write_all(b" ")
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    return;
                }
            }
        }
        // The client may already have given up on this answer.
        let _ = writer.write_all(format!("{answer}\n").as_bytes());
    }
}

/// The result of a `comm.apply`, shaped as the runtime answers it: the protocol it wrote, the
/// lifecycle effect, its message and the `instance_id` of the connection it wrote
/// (specification 11 §6.8.1a; `crates/trust-runtime/src/control/comm_handlers/apply.rs`, which
/// B7c1 made answer the written connection's ID). It gives no `params`, the projection of what the
/// runtime stored, which only the runtime's own files decide: a form then stays as it is, as with a
/// runtime from before that answer; a test that needs them scripts the answer. A secret over an
/// untrusted channel is refused in the runtime's own blocked shape, with the same field and message
/// (specification 11 §6.9.7).
fn comm_apply_answer(request: &Value, untrusted: bool) -> Value {
    let params = &request["params"];
    let protocol = params["protocol"].as_str().unwrap_or_default();
    let action = params["action"].as_str().unwrap_or("upsert");
    if untrusted && secret_values_present(&params["params"], true) {
        return blocked_apply_answer(protocol, action);
    }
    let instance_id = params["instance_id"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| (action == "add").then(|| format!("{protocol}:0")));
    let message = match action {
        "validate" => "Configuration validated. No files were changed.",
        "disable" => {
            "Endpoint disabled. Restart the runtime to apply it; the endpoint stays visible in Devices & Connections."
        }
        _ => "I/O configuration saved. Restart the runtime to apply it.",
    };
    json!({
        "schema_version": 1,
        "protocol": protocol,
        "driver": "",
        "action": action,
        "applied": action != "validate",
        "lifecycle_effect": if action == "validate" { "validate_only" } else { "restart_required" },
        "message": message,
        "instance_id": instance_id,
        "field_errors": [],
    })
}

/// The blocked `comm.apply` answer of a secret over an untrusted channel, as the real runtime's
/// `blocked_response` gives it (`comm_handlers/apply.rs`, specification 11 §6.9.7).
fn blocked_apply_answer(protocol: &str, action: &str) -> Value {
    json!({
        "schema_version": 1,
        "protocol": protocol,
        "driver": "",
        "action": action,
        "applied": false,
        "lifecycle_effect": "blocked",
        "message": "Configuration was not applied. Fix the highlighted fields and try again.",
        "instance_id": null,
        "field_errors": [{ "field": "password", "message": SECRET_REFUSAL }],
    })
}

/// The result of a `comm.test`, shaped as the real runtime answers its network-free branches
/// (specification 25 §5.10; `crates/trust-runtime/src/control/comm_handlers/probe.rs`): a secret
/// over an untrusted channel is blocked, `simulated` and `loopback` need no network, `ethercat` and
/// `gpio` need hardware health, and any other protocol is probed over the network, which a test
/// does not reach, so it answers as a protocol without a test.
fn comm_test_answer(request: &Value, untrusted: bool) -> Value {
    let params = &request["params"];
    let protocol = params["protocol"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let marker_kept = trust_runtime::control::comm_test_keeps_stored_secrets(
        &protocol,
        params["instance_id"].as_str(),
    );
    if untrusted && secret_values_present(&params["params"], marker_kept) {
        let mut answer = comm_test_result(&protocol, true, false, "Connection test was blocked.");
        answer["field_errors"] = json!([{ "field": "password", "message": SECRET_REFUSAL }]);
        return answer;
    }
    let (supported, ok, detail) = match protocol.as_str() {
        "simulated" | "loopback" => (
            true,
            true,
            "This driver does not require a network connection test.",
        ),
        "ethercat" | "gpio" => (
            false,
            false,
            "This driver needs runtime hardware health after restart, not a TCP connection test.",
        ),
        _ => (
            false,
            false,
            "This protocol does not have a Communication test yet.",
        ),
    };
    comm_test_result(&protocol, supported, ok, detail)
}

/// One `comm.test` answer with the fields the runtime gives it; `field_errors` is empty.
fn comm_test_result(protocol: &str, supported: bool, ok: bool, detail: &str) -> Value {
    json!({
        "schema_version": 1,
        "protocol": protocol,
        "supported": supported,
        "ok": ok,
        "detail": detail,
        "field_errors": [],
    })
}

/// The refusal text of a secret over an untrusted runtime control channel, as the runtime writes it
/// (`comm_handlers/apply.rs` and `comm_handlers/probe.rs`).
const SECRET_REFUSAL: &str =
    "Secret fields cannot be sent over an untrusted runtime control channel.";

/// Whether `params` holds a non-empty secret field, as the runtime's `secret_values_present` reads
/// it: the keys of `apply.rs`'s `is_secret_key`, at any depth. The marker `<redacted>` is none
/// where `marker_kept`, as in the runtime's `comm.apply` of an `io.toml` instance and its
/// `comm.test` that names one (`apply/stored_secrets.rs`, `sends_secret`).
fn secret_values_present(params: &Value, marker_kept: bool) -> bool {
    match params {
        Value::Object(values) => values.iter().any(|(key, value)| {
            is_secret_key(key)
                && value.as_str().is_some_and(|value| {
                    let blank = value.trim().is_empty();
                    let kept = marker_kept && value == trust_runtime::security::SECRET_MARKER;
                    !(blank || kept)
                })
                || secret_values_present(value, marker_kept)
        }),
        Value::Array(values) => values
            .iter()
            .any(|value| secret_values_present(value, marker_kept)),
        _ => false,
    }
}

/// Whether `key` names a secret, as the runtime's `is_secret_key` reads it.
fn is_secret_key(key: &str) -> bool {
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "password" | "auth_token" | "token" | "secret" | "client_secret"
    )
}
