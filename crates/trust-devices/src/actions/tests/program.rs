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

/// The installed program's full SHA-256 before another client replaces it, at sequence zero as a
/// plain project folder reports (specification 34 §11.2).
const INSTALLED_DIGEST: &str = concat!(
    "a1b2c3d4e5f60718",
    "a1b2c3d4e5f60718",
    "a1b2c3d4e5f60718",
    "a1b2c3d4e5f60718",
);

/// The full SHA-256 of the program that replaces it, also at sequence zero.
const REPLACEMENT_DIGEST: &str = concat!(
    "b1b2c3d4e5f60718",
    "b1b2c3d4e5f60718",
    "b1b2c3d4e5f60718",
    "b1b2c3d4e5f60718",
);

/// `status` of a runtime that keeps control after `shutdown`, in `state`, for an Admin connection.
fn status(state: &str) -> Value {
    let mut status = fx::status(state, "admin");
    status["program_control"] = json!("keeps_control");
    status
}

/// [`status`] of the runtime that reports `runtime_id`.
fn status_of(state: &str, runtime_id: &str) -> Value {
    let mut status = status(state);
    status["runtime_id"] = json!(runtime_id);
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
            // A legacy runtime without a program store reports the lookup unsupported.
            .answer("program.active", Reply::Refuse("unsupported request"))
            .answer(kind, reply),
    )
}

/// The panel's session after a view in which `runtime` answered with the state `shown` and,
/// when given, the runtime identity `runtime_id`, and the request that pressing that view's
/// program action `id` sends, with the endpoint's token.
fn pressed(
    runtime: &FakeRuntime,
    shown: &str,
    runtime_id: Option<&str>,
    installed: Option<(u64, &str)>,
    id: &str,
) -> (Sessions, ActRequest) {
    let mut panel_status = status(shown);
    if let Some(runtime_id) = runtime_id {
        panel_status["runtime_id"] = json!(runtime_id);
    }
    let mut report = fx::answered(
        TargetOrigin::Configured,
        &runtime.endpoint,
        Some("line"),
        panel_status,
        topology(),
    );
    if let Some((sequence, sha256)) = installed {
        report.live.program = Some(Ok(json!({
            "active": {
                "sequence": sequence,
                "program_sha256": sha256,
            }
        })));
    }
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
    press_with_program(runtime, shown, None, id)
}

/// [`press`] with the installed program identity that the panel's view showed.
fn press_with_program(
    runtime: &FakeRuntime,
    shown: &str,
    installed: Option<(u64, &str)>,
    id: &str,
) -> ActReply {
    let (mut panel, request) = pressed(runtime, shown, None, installed, id);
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
fn replacement_at_sequence_zero_prevents_a_warm_restart() {
    // Specification 25 §5.1 and §6.1 and specification 34 §11.2: a plain project folder reports
    // sequence zero even when another client replaces its program, so the action rechecks both
    // the sequence and the full digest before Start sends its warm restart. Wrong behaviour:
    // taking sequence zero on both sides as the same installed program, so a stale Start
    // restarts the replacement program instead of sending nothing and reading the state again;
    // or refusing the unchanged installed program too.
    let replaced = FakeRuntime::start(
        Script::running()
            .answer("status", Reply::Result(status("stopped")))
            .answer(
                "program.active",
                Reply::Result(json!({
                    "active": { "sequence": 0, "program_sha256": REPLACEMENT_DIGEST }
                })),
            )
            .answer("restart", Reply::Result(json!({ "status": "restarting" }))),
    );
    let (mut panel, request) = pressed(
        &replaced,
        "stopped",
        None,
        Some((0, INSTALLED_DIGEST)),
        "program_start",
    );
    assert_eq!(
        request.op.payload["expected"],
        json!({
            "state": "stopped",
            "held": false,
            "installed": { "sequence": 0, "program_sha256": INSTALLED_DIGEST },
        }),
        "the real action request carries the installed program the panel showed"
    );

    let reply = act(panel.session("dc-test", Instant::now()), request);

    assert!(!reply.ok, "{reply:?}");
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "The target or its program changed since this was shown. Check it and try again."
        )
    );
    assert_eq!(reply.refresh, Refresh::Now);
    let reads = sent(&replaced, "program.active");
    assert_eq!(reads.len(), 1, "the installed program is read back once");
    assert_eq!(reads[0]["auth"], json!(TOKEN));
    assert_eq!(
        sent(&replaced, "restart"),
        Vec::<Value>::new(),
        "no restart reaches the replacement program"
    );

    let unchanged = FakeRuntime::start(
        Script::running()
            .answer("status", Reply::Result(status("stopped")))
            .answer(
                "program.active",
                Reply::Result(json!({
                    "active": { "sequence": 0, "program_sha256": INSTALLED_DIGEST }
                })),
            )
            .answer("restart", Reply::Result(json!({ "status": "restarting" }))),
    );

    let reply = press_with_program(
        &unchanged,
        "stopped",
        Some((0, INSTALLED_DIGEST)),
        "program_start",
    );

    assert!(reply.ok, "{reply:?}");
    assert_eq!(notice(&reply), (Tone::Ok, "The program started."));
    assert_eq!(reply.refresh, Refresh::Now);
    let reads = sent(&unchanged, "program.active");
    assert_eq!(reads.len(), 1, "the installed program is read back once");
    assert_eq!(reads[0]["auth"], json!(TOKEN));
    let restarts = sent(&unchanged, "restart");
    assert_eq!(restarts.len(), 1, "the unchanged program starts once");
    assert_eq!(restarts[0]["params"], json!({"mode": "warm"}));
    assert_eq!(restarts[0]["auth"], json!(TOKEN));
}

#[test]
fn replaced_controller_with_same_program_never_gets_start_or_stop() {
    // Specification 25 §5.1 and §6.1: before Start or Stop reaches a runtime, the answer must
    // still name the controller the panel showed. Another controller at the same endpoint with
    // the same state, hold and installed program receives neither Start nor Stop, and the panel
    // reads the state again; the same identity still lets Stop reach its controller. Wrong
    // behaviour: a stale Start or Stop sent to the replacement controller because the
    // expectation omitted `runtime_id`, or a Stop blocked despite the same identity.
    let start = FakeRuntime::start(
        Script::running()
            .answer("status", Reply::Result(status_of("stopped", "runtime-2")))
            .answer(
                "program.active",
                Reply::Result(json!({
                    "active": { "sequence": 0, "program_sha256": INSTALLED_DIGEST }
                })),
            )
            .answer("restart", Reply::Result(json!({ "status": "restarting" }))),
    );
    let (mut panel, request) = pressed(
        &start,
        "stopped",
        Some("runtime-1"),
        Some((0, INSTALLED_DIGEST)),
        "program_start",
    );
    assert_eq!(
        request.op.payload["expected"],
        json!({
            "runtimeId": "runtime-1",
            "state": "stopped",
            "held": false,
            "installed": { "sequence": 0, "program_sha256": INSTALLED_DIGEST },
        }),
        "the panel carries the controller identity it showed"
    );
    let reply = act(panel.session("dc-test", Instant::now()), request);
    assert!(!reply.ok, "{reply:?}");
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "The target or its program changed since this was shown. Check it and try again."
        )
    );
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(sent(&start, "status").len(), 1, "the state is read once");
    assert_eq!(
        sent(&start, "program.active").len(),
        1,
        "the installed program is read once"
    );
    assert_eq!(
        sent(&start, "restart"),
        Vec::<Value>::new(),
        "no restart reaches the replacement controller"
    );

    let stop = FakeRuntime::start(
        Script::running()
            .answer_in_turn(
                "status",
                vec![
                    Reply::Result(status_of("running", "runtime-2")),
                    Reply::Result(status_of("running", "runtime-1")),
                ],
            )
            .answer("shutdown", Reply::Result(json!({ "stopping": true }))),
    );
    let (mut panel, request) = pressed(&stop, "running", Some("runtime-1"), None, "program_stop");
    let reply = act(panel.session("dc-test", Instant::now()), request);
    assert!(!reply.ok, "{reply:?}");
    assert_eq!(
        notice(&reply),
        (
            Tone::Error,
            "The target or its program changed since this was shown. Check it and try again."
        )
    );
    assert_eq!(reply.refresh, Refresh::Now);
    assert_eq!(
        sent(&stop, "shutdown"),
        Vec::<Value>::new(),
        "no stop reaches the replacement controller"
    );

    let (mut panel, request) = pressed(&stop, "running", Some("runtime-1"), None, "program_stop");
    let reply = act(panel.session("dc-test", Instant::now()), request);
    assert!(reply.ok, "{reply:?}");
    assert_eq!(
        notice(&reply),
        (
            Tone::Ok,
            "The program stopped. The runtime stays connected."
        )
    );
    let shutdowns = sent(&stop, "shutdown");
    assert_eq!(shutdowns.len(), 1, "the same controller stops once");
    assert_eq!(shutdowns[0]["auth"], json!(TOKEN));
}

#[test]
fn failed_recheck_sends_no_restart() {
    // Specification 25 §5.1 and §6.1: before Start sends its warm restart it reads
    // `program.active` again, and a failed or malformed lookup or any refusal other than the
    // legacy unsupported one leaves the installed program unverified. It sends no restart and
    // answers that the target must be checked. Wrong behaviour: treating a permission refusal
    // or a malformed answer as an unknown legacy runtime and restarting, or sending the
    // restart anyway after the failed read.
    for reply in [
        Reply::Refuse("permission_denied"),
        Reply::Raw("not a control response"),
        Reply::Result(json!({ "active": { "sequence": 0 } })),
    ] {
        let runtime = FakeRuntime::start(
            Script::running()
                .answer("status", Reply::Result(status("stopped")))
                .answer("program.active", reply)
                .answer("restart", Reply::Result(json!({"status": "restarting"}))),
        );
        let reply = press(&runtime, "stopped", "program_start");
        assert!(!reply.ok, "{reply:?}");
        assert_eq!(
            notice(&reply),
            (
                Tone::Error,
                "The target or its program changed since this was shown. Check it and try again."
            )
        );
        assert_eq!(reply.refresh, Refresh::Now);
        let reads = sent(&runtime, "program.active");
        assert_eq!(reads.len(), 1, "the installed program is rechecked once");
        assert_eq!(reads[0]["auth"], json!(TOKEN));
        assert_eq!(
            sent(&runtime, "restart"),
            Vec::<Value>::new(),
            "no restart follows an unreadable program identity"
        );
    }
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
