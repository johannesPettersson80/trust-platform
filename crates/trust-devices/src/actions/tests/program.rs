//! The program's `Start`, `Resume` and `Stop` of a runtime that the extension does not launch
//! (specification 25 §5.1 and §6.1): what pressing each sends, against the scripted fake runtime,
//! so nothing reaches the network. Each press is taken from the view that the panel showed, as the
//! extension sends it. Every expected value is written out from the specification.

use std::time::Instant;

use serde_json::{json, Map, Value};
use trust_runtime::control::offline_comm_schema_json;

use crate::actions::act;
use crate::controller::Sending;
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::gather::ProjectInputs;
use crate::request::{ActOp, ActRequest, HostFacts, RunMode, Token};
use crate::session::Sessions;
use crate::targets::TargetOrigin;
use crate::view::tests::fixtures as fx;
use crate::view::types::{ActReply, Op, Refresh, Tone};

/// The token that the extension stored for the runtime's control endpoint.
const TOKEN: &str = "token-1";

/// `status` of a runtime that keeps control after `shutdown`, in `state`, for an Admin connection.
fn status(state: &str) -> Value {
    let mut status = fx::status(state, "admin");
    status["program_control"] = json!("keeps_control");
    status
}

/// A `fleet.topology` answer: the runtime `line` on `host:line-pc`, without connections.
fn topology() -> Value {
    json!({
        "schema_version": 4,
        "hosts": [{
            "host_id": "host:line-pc", "hostname": "line-pc", "arch": "aarch64", "os": "linux",
            "ips": ["127.0.0.1"], "containers": [], "source": "self",
            "runtimes": [{
                "runtime_id": "line", "name": "line", "mode": "online", "cycle_ms": 10,
                "health": "connected", "detail": "Runtime answered fleet.topology.",
                "source": "self", "endpoints": [],
            }],
        }],
        "links": [], "shared": [], "external": [],
    })
}

/// A runtime at its fake's endpoint that answers `status` with the state `now`, and `kind` with
/// `reply`.
fn runtime(now: &str, kind: &str, reply: Reply) -> FakeRuntime {
    FakeRuntime::start(
        Script::running()
            .answer("status", Reply::Result(status(now)))
            .answer(kind, reply),
    )
}

/// The panel's session after a view in which `runtime` answered with the state `shown`, and the
/// request that pressing that view's program action `id` sends, with the endpoint's token.
fn pressed(runtime: &FakeRuntime, shown: &str, id: &str) -> (Sessions, ActRequest) {
    let report = fx::answered(
        TargetOrigin::Configured,
        &runtime.endpoint,
        Some("line"),
        status(shown),
        topology(),
    );
    let inputs = ProjectInputs {
        projects: Vec::new(),
        chosen: None,
        topology: None,
        managed: Ok(Vec::new()),
        catalog: offline_comm_schema_json(None),
    };
    let gathered = fx::gathered(inputs, vec![report]);
    let view = crate::view::project(
        &gathered,
        &fx::request(fx::host(RunMode::Online, "")),
        None,
        fx::NOW_MS,
    );
    let mut panel = Sessions::default();
    panel
        .session("dc-test", Instant::now())
        .remember(&gathered, &view);
    let line = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .find(|runtime| runtime.name == "line")
        .expect("a runtime named line");
    let action = line
        .inspector
        .primary
        .iter()
        .find(|action| action.id == id)
        .unwrap_or_else(|| panic!("{id} among {:?}", line.inspector.primary));
    assert!(action.enabled, "{id} is enabled while {shown}");
    let Op::Rust { action, payload } = &action.op else {
        panic!("{id} is a Rust action: {:?}", action.op);
    };
    let mut request = ActRequest {
        session: "dc-test".to_owned(),
        op: ActOp {
            action: action.clone(),
            payload: payload.clone(),
        },
        values: Map::new(),
        project: None,
        host: HostFacts::default(),
    };
    request
        .host
        .tokens
        .insert(runtime.endpoint.clone(), Token::new(TOKEN));
    (panel, request)
}

/// Presses the program action `id` that the panel showed while `runtime` answered `shown`.
fn press(runtime: &FakeRuntime, shown: &str, id: &str) -> ActReply {
    let (mut panel, request) = pressed(runtime, shown, id);
    act(panel.session("dc-test", Instant::now()), request)
}

/// The requests of type `kind` that reached `runtime`.
fn sent(runtime: &FakeRuntime, kind: &str) -> Vec<Value> {
    runtime
        .requests()
        .into_iter()
        .filter(|request| request["type"] == kind)
        .collect()
}

/// The notice of `reply`, by its tone and text.
fn notice(reply: &ActReply) -> (Tone, &str) {
    let notice = reply.notice.as_ref().expect("the outcome is a notice");
    (notice.tone, notice.text.as_str())
}

#[test]
fn start_reads_the_state_again_and_sends_one_warm_restart() {
    // Specification 25 §5.1 and §6.1: Start of a stopped program reads the runtime's `status`
    // again, with the token the extension stored for its endpoint, and sends `restart` with the
    // mode `warm` once; the notice says `The program started.` and the panel reads the runtime
    // again. Wrong behaviour: the answer `The action 'runtime.program_start' is not available
    // yet.` that every press gave before, a cold restart (RETAIN reset at every Stop and Start), a
    // request without the token, a second restart, or a restart sent without reading the state.
    let runtime = runtime(
        "stopped",
        "restart",
        Reply::Result(json!({"status": "restarting"})),
    );

    let reply = press(&runtime, "stopped", "program_start");

    assert!(reply.ok, "{reply:?}");
    assert_eq!(notice(&reply), (Tone::Ok, "The program started."));
    assert_eq!(reply.refresh, Refresh::Now);
    let reads = sent(&runtime, "status");
    assert_eq!(reads.len(), 1, "the state is read again once");
    assert_eq!(reads[0]["auth"], json!(TOKEN));
    let restarts = sent(&runtime, "restart");
    assert_eq!(restarts.len(), 1, "one restart");
    assert_eq!(restarts[0]["params"], json!({"mode": "warm"}));
    assert_eq!(restarts[0]["auth"], json!(TOKEN));
}

#[test]
fn an_empty_store_at_the_second_read_prevents_a_warm_restart() {
    // A stale Start must not send a restart just because the runtime still reports stopped.
    let runtime = runtime(
        "stopped",
        "program.active",
        Reply::Result(json!({"active": null})),
    );
    let reply = press(&runtime, "stopped", "program_start");
    assert!(!reply.ok);
    assert_eq!(reply.refresh, Refresh::Now);
    let reads = sent(&runtime, "program.active");
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0]["auth"], json!(TOKEN));
    assert_eq!(sent(&runtime, "restart"), Vec::<Value>::new());
}

#[test]
fn stop_sends_shutdown_and_resume_sends_resume() {
    // Specification 25 §6.1: Stop of a running program sends `shutdown` once and says `The
    // program stopped. The runtime stays connected.`; Resume of a paused program sends `resume`
    // once and says `The program continues.` Wrong behaviour: Stop sent as anything but
    // `shutdown`, Resume sent as a restart (which would re-initialize the paused program's
    // variables), or either sent twice.
    let running = runtime(
        "running",
        "shutdown",
        Reply::Result(json!({"stopping": true})),
    );
    let reply = press(&running, "running", "program_stop");
    assert!(reply.ok, "{reply:?}");
    assert_eq!(
        notice(&reply),
        (
            Tone::Ok,
            "The program stopped. The runtime stays connected."
        )
    );
    assert_eq!(sent(&running, "program.active"), Vec::<Value>::new());
    assert_eq!(sent(&running, "shutdown").len(), 1);
    assert_eq!(sent(&running, "restart"), Vec::<Value>::new());

    let paused = runtime(
        "paused",
        "resume",
        Reply::Result(json!({"status": "resumed"})),
    );
    let reply = press(&paused, "paused", "program_resume");
    assert!(reply.ok, "{reply:?}");
    assert_eq!(notice(&reply), (Tone::Ok, "The program continues."));
    assert_eq!(sent(&paused, "program.active"), Vec::<Value>::new());
    assert_eq!(sent(&paused, "resume").len(), 1);
    assert_eq!(sent(&paused, "restart"), Vec::<Value>::new());
}

#[test]
fn a_runtime_whose_state_changed_since_the_panel_showed_it_gets_nothing() {
    // Specification 25 §6.1: before it sends, the panel reads the runtime's state again; when it
    // changed since the panel showed it, it sends nothing, says so and reads the runtime again.
    // Here the panel showed the program stopped and another tool started it meanwhile. Wrong
    // behaviour: a warm restart of the running program, which would give its variables their
    // initial values, because the panel acted on what it showed earlier.
    let runtime = runtime(
        "running",
        "restart",
        Reply::Result(json!({"status": "restarting"})),
    );

    let reply = press(&runtime, "stopped", "program_start");

    assert!(!reply.ok);
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "The target or its program changed since this was shown. Check it and try again."
        )
    );
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(
        sent(&runtime, "restart"),
        Vec::<Value>::new(),
        "nothing is sent"
    );
}

#[test]
fn a_refusal_is_shown_and_an_unreadable_answer_is_never_followed_by_the_request_again() {
    // Specification 25 §6.1: a request that the runtime refuses shows the runtime's reason; one
    // whose answer cannot be read may have acted, so the panel never sends it again and reads the
    // state instead. Wrong behaviour: a refusal replaced by a success or a generic text, or a
    // retried restart that restarts the program a second time.
    let refusing = runtime("stopped", "restart", Reply::Refuse("no_installed_program"));
    let reply = press(&refusing, "stopped", "program_start");
    assert!(!reply.ok);
    assert_eq!(
        notice(&reply),
        (Tone::Error, "The runtime refused: no installed program")
    );
    assert_eq!(sent(&refusing, "restart").len(), 1);

    let garbled = runtime("stopped", "restart", Reply::Raw("not a control response"));
    let reply = press(&garbled, "stopped", "program_start");
    assert!(!reply.ok);
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "The runtime did not answer. Its state is read again; the request is not sent twice."
        )
    );
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(sent(&garbled, "restart").len(), 1, "never sent twice");
}

#[test]
fn a_second_press_while_a_request_to_the_runtime_runs_sends_nothing() {
    // Specification 25 §6.1: one request to a runtime runs at a time, from the bar or from Devices
    // & Connections; another waits for nothing and is refused. Wrong behaviour: a double click
    // that restarts the program twice, or a second press that blocks the panel until the first
    // ends.
    let runtime = runtime(
        "stopped",
        "restart",
        Reply::Result(json!({"status": "restarting"})),
    );
    let first = Sending::take(&runtime.endpoint).expect("no request to the runtime runs yet");

    let reply = press(&runtime, "stopped", "program_start");

    assert!(!reply.ok);
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "Another request to this runtime is still running."
        )
    );
    assert_eq!(
        runtime.requests(),
        Vec::<Value>::new(),
        "nothing reached the runtime"
    );
    drop(first);
    assert!(press(&runtime, "stopped", "program_start").ok);
}
