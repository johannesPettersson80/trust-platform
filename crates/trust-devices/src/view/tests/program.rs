//! The program's `Start`, `Resume` and `Stop` of a runtime that keeps control after `shutdown`
//! (specification 25 §5.1 and §6.1, decision O4): Devices & Connections offers the controller
//! bar's two program controls, decided by the bar's rules, so that the panel and the bar never
//! disagree. Every expected value is written out from the table and the words of §6.1.

use std::time::Duration;

use serde_json::{json, Value};
use trust_runtime_client::TargetProbe;

use super::fixtures::{action, host, keeps_control, probed, runtime_named, status};
use super::runtimes::{ids, lifecycle, remote, view, CELL};
use crate::fake_runtime::{FakeRuntime, Reply, Script};
use crate::gather::{gather, Budget, Cache};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::types::{Action, Confirm, Emphasis, Op};

/// The program actions of the runtime `cell`, which keeps control and answers `status` with
/// `answer`, in the order the inspector shows them.
fn program_actions(answer: Value) -> Vec<Action> {
    let shown = remote(keeps_control(answer), host(RunMode::Online, ""));
    runtime_named(&shown, "cell")
        .inspector
        .primary
        .iter()
        .filter(|action| action.id.starts_with("program_"))
        .cloned()
        .collect()
}

/// The program actions that a state shows, in order: each one's id and, when it is disabled, its
/// reason.
type Expected = [(&'static str, Option<&'static str>); 2];

/// `status` of a program that the debugger holds at a breakpoint.
fn held() -> Value {
    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    held
}

#[test]
fn the_panel_offers_the_bars_start_and_stop_in_every_state() {
    // Specification 25 §6.1, the table of a connected runtime, which §5.1 makes the panel's rule:
    // Stopped: Start, Stop disabled. Running: Start disabled, Stop. Paused: Resume in Start's
    // place, Stop. Paused in the debugger: Resume disabled, Stop. Faulted: Start disabled, Stop.
    // Both controls show in every state, a disabled one with the bar's reason. Wrong behaviour:
    // the panel's earlier one-action rule (no Resume for a paused program, no Stop beside it, a
    // Start that hides while the program runs), or a state in which the panel and the bar
    // disagree.
    let cases: [(Value, Expected); 5] = [
        (
            status("stopped", "admin"),
            [
                ("program_start", None),
                ("program_stop", Some("The program is stopped.")),
            ],
        ),
        (
            status("running", "admin"),
            [
                ("program_start", Some("The program is running.")),
                ("program_stop", None),
            ],
        ),
        (
            status("paused", "admin"),
            [("program_resume", None), ("program_stop", None)],
        ),
        (
            held(),
            [
                (
                    "program_resume",
                    Some("The debugger holds the program. Continue it in the debug toolbar."),
                ),
                ("program_stop", None),
            ],
        ),
        (
            status("faulted", "admin"),
            [
                (
                    "program_start",
                    Some("The program faulted. Stop it first, or restart it."),
                ),
                ("program_stop", None),
            ],
        ),
    ];
    for (answer, expected) in cases {
        let state = answer["state"].clone();
        let actions = program_actions(answer);
        assert_eq!(
            ids(&actions),
            expected.map(|(id, _)| id),
            "{state}: Start or Resume, then Stop"
        );
        for (shown, (id, reason)) in actions.iter().zip(expected) {
            assert_eq!(shown.enabled, reason.is_none(), "{state}: {id}");
            assert_eq!(shown.reason.as_deref(), reason, "{state}: {id}");
            if reason.is_some() {
                assert_eq!(shown.emphasis, Emphasis::Quiet, "{state}: {id}");
            }
        }
    }
}

#[test]
fn the_panel_disables_start_only_for_an_explicitly_empty_store() {
    // Spec 25 §§5.1 and 6.1: a stopped runtime with no program must not offer Start, and a ready
    // Start carries the installed program's sequence and full digest so the action can recheck
    // it. A runtime without a store refuses the query, which is not an empty store (34 §11.2).
    let full_digest = concat!(
        "0123456789abcdef",
        "0123456789abcdef",
        "0123456789abcdef",
        "0123456789abcdef",
    );
    let identity = json!({ "sequence": 0, "program_sha256": full_digest });
    let installed = json!({
        "active": { "sequence": 0, "program_sha256": full_digest }
    });
    for (reply, reason, installed_identity) in [
        (
            Reply::Result(json!({ "active": null })),
            Some("No program is installed. Download one first."),
            None,
        ),
        (Reply::Result(installed), None, Some(identity)),
        (Reply::Refuse("unsupported request"), None, None),
    ] {
        let cell = super::fixtures::runtime("cell", "cell", "connected", Vec::new());
        let topology = super::fixtures::report("host:cell", "cell", &["127.0.0.1"], vec![cell]);
        let runtime = FakeRuntime::start(
            Script::running()
                .answer(
                    "status",
                    Reply::Result(keeps_control(status("stopped", "admin"))),
                )
                .answer("fleet.topology", Reply::Result(topology))
                .answer("program.active", reply),
        );
        let request = super::fixtures::request(host(RunMode::Online, &runtime.endpoint));
        let gathered = gather(&request, None, &mut Cache::default(), &Budget::default());
        let shown = crate::view::project(&gathered, &request, None, super::fixtures::NOW_MS);
        let cell = runtime_named(&shown, "cell");
        let start = action(&cell.inspector.primary, "program_start");
        let stop = action(&cell.inspector.primary, "program_stop");
        assert_eq!(runtime.count("program.active"), 1);
        assert_eq!(start.enabled, reason.is_none());
        assert_eq!(start.reason.as_deref(), reason);
        assert!(
            !stop.enabled,
            "Stop is disabled while the program is stopped"
        );
        assert_eq!(stop.reason.as_deref(), Some("The program is stopped."));
        if let Some(identity) = installed_identity {
            assert_eq!(
                start.op,
                Op::Rust {
                    action: "runtime.program_start".to_owned(),
                    payload: json!({
                        "runtime": cell.id.as_str(),
                        "endpoint": runtime.endpoint,
                        "expected": {
                            "state": "stopped",
                            "held": false,
                            "installed": identity,
                        },
                    }),
                },
                "the ready Start carries the installed program's full identity"
            );
        }
    }
}

#[test]
fn program_read_failure_on_panel_disables_start() {
    // Specification 25 §6.1 and §5.1: a timeout, malformed answer or refusal other than an
    // explicit unsupported lookup disables Start until the installed program can be read again,
    // with the cannot-verify reason; it is not an empty store and leaves Stop as it was. Wrong
    // behaviour: treating an unreadable store as unknown and offering Start, as empty and
    // saying no program is installed, or disabling Stop with the read failure.
    let budget = Budget {
        request: Duration::from_millis(100),
        ..Budget::default()
    };
    for reply in [
        Reply::Refuse("permission_denied"),
        Reply::Raw("not a control response"),
        Reply::Result(json!({ "active": { "sequence": 0 } })),
        Reply::Silent,
    ] {
        let cell = super::fixtures::runtime("cell", "cell", "connected", Vec::new());
        let topology = super::fixtures::report("host:cell", "cell", &["127.0.0.1"], vec![cell]);
        let runtime = FakeRuntime::start(
            Script::running()
                .answer(
                    "status",
                    Reply::Result(keeps_control(status("stopped", "admin"))),
                )
                .answer("fleet.topology", Reply::Result(topology))
                .answer("program.active", reply),
        );
        let request = super::fixtures::request(host(RunMode::Online, &runtime.endpoint));
        let gathered = gather(&request, None, &mut Cache::default(), &budget);
        let shown = crate::view::project(&gathered, &request, None, super::fixtures::NOW_MS);
        let cell = runtime_named(&shown, "cell");
        let start = action(&cell.inspector.primary, "program_start");
        let stop = action(&cell.inspector.primary, "program_stop");
        assert_eq!(runtime.count("program.active"), 1);
        assert!(
            !start.enabled,
            "Start is disabled when the program is unreadable"
        );
        assert_eq!(
            start.reason.as_deref(),
            Some("Cannot verify the installed program. Check the connection and try again.")
        );
        assert!(
            !stop.enabled,
            "Stop is disabled while the program is stopped"
        );
        assert_eq!(stop.reason.as_deref(), Some("The program is stopped."));
    }
}

#[test]
fn each_program_control_sends_its_action_with_the_state_it_was_decided_from() {
    // Specification 25 §5.1 and §6.1: Start and Resume are filled, Stop is outlined and asks the
    // bar's confirmation, naming the target and that its outputs take their stop state. Each
    // sends the Rust action of its name with the runtime and the state the panel showed, so that
    // the language server acts only while the runtime still answers that state; the request
    // itself is decided again from the runtime's answer, never taken from the payload. The
    // session stays Connect and Disconnect. Wrong behaviour: a Stop without the confirmation, a
    // payload that carries the request to send (a stale `restart` after a change of state), or a
    // program action in the lifecycle slot.
    let stopped = remote(
        keeps_control(status("stopped", "admin")),
        host(RunMode::Online, ""),
    );
    let cell = runtime_named(&stopped, "cell");
    assert_eq!(lifecycle(cell).id, "connect");
    let start = action(&cell.inspector.primary, "program_start");
    assert_eq!(start.label, "Start");
    assert_eq!(start.emphasis, Emphasis::Primary);
    assert_eq!(start.confirm, None);
    assert_eq!(
        start.op,
        Op::Rust {
            action: "runtime.program_start".to_owned(),
            payload: json!({
                "runtime": cell.id.as_str(),
                "endpoint": CELL,
                "expected": { "state": "stopped", "held": false },
            }),
        }
    );

    let running = remote(
        keeps_control(status("running", "admin")),
        host(RunMode::Online, ""),
    );
    let cell = runtime_named(&running, "cell");
    let stop = action(&cell.inspector.primary, "program_stop");
    assert_eq!(stop.label, "Stop");
    assert_eq!(stop.emphasis, Emphasis::Secondary);
    assert_eq!(
        stop.confirm,
        Some(Confirm {
            text: "Stop the program on cell? Its outputs take their stop state.".to_owned(),
            confirm: "Stop".to_owned(),
            cancel: "Cancel".to_owned(),
        })
    );
    assert_eq!(
        stop.op,
        Op::Rust {
            action: "runtime.program_stop".to_owned(),
            payload: json!({
                "runtime": cell.id.as_str(),
                "endpoint": CELL,
                "expected": { "state": "running", "held": false },
            }),
        }
    );

    let resume = program_actions(status("paused", "admin"));
    let resume = action(&resume, "program_resume");
    assert_eq!(resume.label, "Resume");
    assert_eq!(resume.emphasis, Emphasis::Primary);
    assert_eq!(resume.confirm, None);
    let Op::Rust { action: name, .. } = &resume.op else {
        panic!("Resume is a Rust action: {:?}", resume.op);
    };
    assert_eq!(name, "runtime.program_resume");

    // A held program's actions name the hold, so that a release of the hold acts on nothing.
    let held = program_actions(held());
    let Op::Rust { payload, .. } = &action(&held, "program_stop").op else {
        panic!("Stop is a Rust action");
    };
    assert_eq!(
        payload["expected"],
        json!({ "state": "paused", "held": true })
    );

    // A runtime that does not answer has no program actions: its existing launch path stays.
    let gone = view(
        vec![probed(
            TargetOrigin::Configured,
            CELL,
            Some("cell"),
            TargetProbe::Unreachable,
        )],
        host(RunMode::Online, ""),
    );
    let primary = ids(&runtime_named(&gone, "cell").inspector.primary);
    assert!(!primary.iter().any(|id| id.starts_with("program_")));
}

#[test]
fn each_program_control_needs_the_role_the_registry_names() {
    // Specification 25 §6.1 and specification 11: Start (`restart`) and Resume (`resume`) need
    // the Operator role and Stop (`shutdown`) the Admin role; below it the control stays visible,
    // disabled, and its reason names the role needed and the connection's role. A runtime that
    // does not report the connection's role gets the bar's reason. Wrong behaviour: a control
    // enabled below its role, a reason without the two roles, or a control enabled for a
    // connection whose role is unknown.
    let running = program_actions(status("running", "engineer"));
    let stop = action(&running, "program_stop");
    assert!(!stop.enabled, "shutdown needs Admin (specification 11)");
    assert_eq!(
        stop.reason.as_deref(),
        Some("Stopping the program needs the Admin role; this connection has the Engineer role.")
    );
    assert_eq!(stop.emphasis, Emphasis::Quiet);
    assert_eq!(stop.confirm, None, "a disabled Stop asks nothing");

    let stopped = program_actions(status("stopped", "viewer"));
    let start = action(&stopped, "program_start");
    assert!(!start.enabled, "restart needs Operator (specification 11)");
    assert_eq!(
        start.reason.as_deref(),
        Some("Starting the program needs the Operator role; this connection has the Viewer role.")
    );
    assert!(
        action(
            &program_actions(status("stopped", "operator")),
            "program_start"
        )
        .enabled
    );

    let mut unknown = status("stopped", "admin");
    unknown["access"] = json!(null);
    let unknown = program_actions(unknown);
    let start = action(&unknown, "program_start");
    assert!(!start.enabled);
    assert_eq!(
        start.reason.as_deref(),
        Some("The runtime did not report this connection's role.")
    );
}
