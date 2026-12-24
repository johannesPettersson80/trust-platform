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
use crate::view::types::{Action, Confirm, DevicesView, Emphasis, Op, Tone};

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

/// `status` of a program that the debugger holds at a breakpoint.
fn held() -> Value {
    let mut held = status("paused", "admin");
    held["debug_hold"] = json!({ "reason": "breakpoint" });
    held
}

#[test]
fn the_panel_offers_what_the_bar_allows_in_every_state() {
    // Specification 25 §6.1, the table of a connected runtime, and §5.12: the panel shows the one
    // of Start and Stop that applies. Stopped: Start. Running: Stop. Paused: Resume and Stop.
    // Paused in the debugger: Stop, as the debugger continues the program. Faulted: Stop. Wrong
    // behaviour: a paused program without Resume or without Stop, a control that the bar refuses
    // in that state, or no way to stop a program.
    let cases: [(Value, &[&str]); 5] = [
        (status("stopped", "admin"), &["program_start"]),
        (status("running", "admin"), &["program_stop"]),
        (
            status("paused", "admin"),
            &["program_resume", "program_stop"],
        ),
        (held(), &["program_stop"]),
        (status("faulted", "admin"), &["program_stop"]),
    ];
    for (answer, expected) in cases {
        let state = answer["state"].clone();
        let actions = program_actions(answer);
        assert_eq!(ids(&actions), expected, "{state}");
        assert!(actions.iter().all(|action| action.enabled), "{state}");
    }
}

/// Specification 25 §6.1, "the transfer place": `Download` while the program does not run, `Online Change` while it
/// runs, is paused, held or faulted, as in the toolbar. Wrong behaviour caught: a program at a breakpoint whose
/// panel shows a grey `Download` that says `or change it with Online Change`, a button that is not there.
#[test]
fn the_panel_shows_the_transfer_of_the_toolbar() {
    let transfer = |answer: Value| {
        let shown = remote(keeps_control(answer), host(RunMode::Online, ""));
        let panel = &runtime_named(&shown, "cell").inspector;
        let shown = panel.primary.iter().find(|action| action.id == "transfer");
        let shown = shown.expect("its place");
        (shown.label.clone(), shown.reason.clone())
    };
    let label = |answer: Value| transfer(answer).0;
    assert_eq!(label(status("stopped", "admin")), "Download");
    for state in ["running", "paused", "faulted"] {
        assert_eq!(label(status(state, "admin")), "Online Change", "{state}");
    }
    let (label, reason) = transfer(held());
    assert_eq!(label, "Online Change");
    assert_eq!(
        reason.as_deref(),
        Some("Continue the held scan before an Online Change.")
    );
}

/// Specification 25 §5.5: the debugger that holds a program can be gone, as after `End Debug`. Catches a machine that
/// stands still while its panel says nothing of who holds it and what lets it go on.
#[test]
fn the_panel_says_what_lets_a_held_program_go_on() {
    let about = |answer: Value| {
        let shown = remote(keeps_control(answer), host(RunMode::Online, ""));
        runtime_named(&shown, "cell").inspector.about.clone()
    };
    assert_eq!(
        about(status("paused", "admin")).as_deref(),
        Some("The program is held. Its outputs keep their values.")
    );
    assert_eq!(
        about(held()).as_deref(),
        Some(
            "A debugger holds the program, and its outputs keep their values. Continue in the debugger \
             lets it go on."
        )
    );
}

/// The runtime `cell`, stopped, with `answer` for `program.active`, as the panel draws it for a role.
fn stopped_with(answer: Reply, role: &str) -> (FakeRuntime, DevicesView) {
    let cell = super::fixtures::runtime("cell", "cell", "connected", Vec::new());
    let topology = super::fixtures::report("host:cell", "cell", &["127.0.0.1"], vec![cell]);
    let runtime = FakeRuntime::start(
        Script::running()
            .answer(
                "status",
                Reply::Result(keeps_control(status("stopped", role))),
            )
            .answer("fleet.topology", Reply::Result(topology))
            .answer("program.active", answer),
    );
    let request = super::fixtures::request(host(RunMode::Online, &runtime.endpoint));
    let gathered = gather(&request, None, &mut Cache::default(), &Budget::default());
    let shown = crate::view::project(&gathered, &request, None, super::fixtures::NOW_MS);
    assert_eq!(runtime.count("program.active"), 1);
    (runtime, shown)
}

/// Specification 25 §5.1 and §5.5: a runtime whose store is empty waits for its first program, as every
/// runtime does after its installation. The card says so and offers the one thing that helps. Catches a
/// card that says `Stopped`, with a Start that cannot work, a Debug and Live Values of nothing.
#[test]
fn a_runtime_without_a_program_offers_the_download() {
    let empty = || Reply::Result(json!({ "active": null }));
    let (_runtime, shown) = stopped_with(empty(), "admin");
    let cell = runtime_named(&shown, "cell");
    assert_eq!(
        (cell.state.word.as_str(), cell.state.tone),
        ("No program", Tone::Neutral)
    );
    assert_eq!(
        cell.next.as_ref().map(|next| next.id.as_str()),
        Some("transfer")
    );
    assert!(!cell.started);
    assert_eq!(
        cell.inspector.about.as_deref(),
        Some("It has no program yet. Download puts the program of this project on it.")
    );
    let offered: Vec<_> = cell
        .inspector
        .primary
        .iter()
        .map(|action| (action.label.as_str(), action.emphasis, action.enabled))
        .collect();
    assert_eq!(offered, [("Download", Emphasis::Primary, true)]);

    // Who may not download reads why, and the button does not look like the way on.
    let (_runtime, shown) = stopped_with(empty(), "viewer");
    let download = &runtime_named(&shown, "cell").inspector.primary[0];
    assert!(
        !download.enabled && download.reason.is_some(),
        "{download:?}"
    );
    assert_ne!(download.emphasis, Emphasis::Primary);
}

#[test]
fn start_carries_the_installed_program_that_was_shown() {
    // Spec 25 §§5.1 and 6.1: a ready Start carries the installed program's sequence and full digest
    // so the action can recheck it. A runtime without a store refuses the query, which is not an
    // empty store (34 §11.2).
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
    for (reply, installed_identity) in [
        (Reply::Result(installed), Some(identity)),
        (Reply::Refuse("unsupported request"), None),
    ] {
        let (runtime, shown) = stopped_with(reply, "admin");
        let cell = runtime_named(&shown, "cell");
        assert_eq!(cell.state.word, "Stopped");
        let start = action(&cell.inspector.primary, "program_start");
        assert!(start.enabled);
        assert_eq!(start.reason, None);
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
    // with the cannot-verify reason; it is not an empty store. Wrong
    // behaviour: treating an unreadable store as unknown and offering Start, as empty and
    // saying no program is installed.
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
        assert_eq!(runtime.count("program.active"), 1);
        assert!(
            !start.enabled,
            "Start is disabled when the program is unreadable"
        );
        assert_eq!(
            start.reason.as_deref(),
            Some("Cannot verify the installed program. Check the connection and try again.")
        );
    }
}

#[test]
fn each_program_control_sends_its_action_with_the_state_it_was_decided_from() {
    // Specification 25 §5.1 and §6.1: Start and Resume are filled, Stop is outlined and asks the
    // bar's confirmation, naming the target and that its outputs take their stop state. Each
    // sends the Rust action of its name with the runtime and the state the panel showed, so that
    // the language server acts only while the runtime still answers that state; the request
    // itself is decided again from the runtime's answer, never taken from the payload. The
    // program's action comes first. Wrong behaviour: a Stop without the confirmation, or a payload
    // that carries the request to send (a stale `restart` after a change of state).
    let stopped = remote(
        keeps_control(status("stopped", "admin")),
        host(RunMode::Online, ""),
    );
    let cell = runtime_named(&stopped, "cell");
    assert_eq!(lifecycle(cell).id, "program_start");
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
    assert_eq!(
        ids(&running),
        ["program_stop"],
        "never the Start of a running program"
    );
    let stop = action(&running, "program_stop");
    assert!(!stop.enabled, "shutdown needs Admin (specification 11)");
    assert_eq!(
        stop.reason.as_deref(),
        Some("Stopping the program needs the Admin role; this connection has the Engineer role.")
    );
    assert_eq!(stop.emphasis, Emphasis::Quiet);
    assert_eq!(stop.confirm, None, "a disabled Stop asks nothing");

    // The card has the button too, grey, with the same reason (specification 25 §5.5).
    let shown = remote(
        keeps_control(status("running", "engineer")),
        host(RunMode::Online, ""),
    );
    let on_the_card = runtime_named(&shown, "cell").next.as_ref();
    let on_the_card =
        on_the_card.map(|next| (next.label.as_str(), next.enabled, next.reason.as_deref()));
    assert_eq!(
        on_the_card,
        Some((stop.label.as_str(), false, stop.reason.as_deref()))
    );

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

/// Specification 25 §5.12: a program that a device stopped leads to that device, and the device says
/// that it stops the program and where that is chosen. Catches a runtime that says `Fault` and
/// leaves the user to find out which of its devices it was.
#[test]
fn a_program_that_a_device_stopped_leads_to_the_device() {
    use super::peers::{connection, endpoint_of, peer, plain, topology_of, view_of, PEER};

    let why = "modbus tcp 10.0.0.5:502: the server closed the connection";
    let mut meter = endpoint_of(
        "endpoint:runtime-a:modbus_tcp",
        "modbus_tcp",
        "Modbus meter",
        "error",
        &format!("Driver faulted: {why}"),
    );
    meter["address"] = json!("10.0.0.5:502");
    meter["params"] = json!({ "address": "10.0.0.5:502", "unit_id": 1 });
    let mut topology = topology_of(vec![meter], Vec::new(), Vec::new());
    topology["hosts"][0]["runtimes"][0]["detail"] = json!(format!(
        "Runtime reported a fault: i/o driver error '{why}'"
    ));
    let view = view_of(
        vec![peer(PEER, "faulted", topology, None)],
        host(RunMode::Online, ""),
        plain(),
    );

    let meter = connection(&view, "Modbus meter");
    let problem = meter.inspector.problem.as_ref().expect("why it failed");
    assert_eq!(problem.title, "The device closed the connection");
    let text = problem.text.as_deref().expect("what to check");
    assert!(
        text.ends_with("The program stops when this device fails. Its settings can change that."),
        "{text}"
    );

    let line = view
        .computers
        .iter()
        .flat_map(|computer| &computer.runtimes)
        .find(|runtime| runtime.name == "Line runtime")
        .expect("the runtime");
    assert!(line.started, "it was started, and stopped on a fault");
    let problem = line.inspector.problem.as_ref().expect("why it stopped");
    assert_eq!(problem.title, "The program stopped on a fault");
    assert_eq!(
        problem.text.as_deref(),
        Some("Modbus meter closed the connection. The program is set to stop when that happens.")
    );
    assert!(
        problem.fix.iter().any(|fix| fix.label == "Show"),
        "{:?}",
        problem.fix
    );
    assert_eq!(view.summary.faults, 1, "one cause is one fault");
}
