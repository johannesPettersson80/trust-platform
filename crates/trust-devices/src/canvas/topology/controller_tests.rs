//! Tests of the sidebar controller projection onto the active canvas inspector (specification 25
//! §5.1, §5.12, §5.15 and §6.1). Every expected value comes from the controller bar's own rules and
//! the selected runtime's actual status, never from a second copy of the policy.

use serde_json::{json, Value};

use crate::canvas::controls::RuntimeNodeControl;
use crate::canvas::tests::{answered, fleet_of, report, runtime};
use crate::canvas::{CanvasFleet, FleetRuntimeView};
use crate::controller::{bar, Facts, Gate, Installed, Owner, Process, TargetKind};
use crate::texts::connections as connection_texts;
use crate::texts::controller as controller_texts;
use crate::texts::graph as graph_texts;

const ENDPOINT: &str = "tcp://10.0.0.9:9901";

fn status(state: &str, program_control: &str, debug_enabled: bool, role: &str) -> Value {
    json!({
        "runtime_id": "controller-1",
        "state": state,
        "program_control": program_control,
        "debug_enabled": debug_enabled,
        "access": { "role": role, "io": { "write": true, "force": true } },
    })
}

fn installed() -> Installed {
    Installed::Program {
        sequence: 7,
        sha256: "a".repeat(64),
    }
}

/// The `controller` request field built from the real Rust controller bar and expected identity.
fn controller_projection(
    status: &Value,
    connected: bool,
    debugging: bool,
    installed: Installed,
) -> Value {
    with_process(
        status,
        connected,
        debugging,
        installed,
        Process::Unavailable,
    )
}

fn with_process(
    status: &Value,
    connected: bool,
    debugging: bool,
    installed: Installed,
    process: Process,
) -> Value {
    let facts = Facts {
        owner: Owner::Session,
        name: "Line 2",
        endpoint: Some(ENDPOINT),
        process,
        connected,
        status: Some(status),
        installed,
        debugging,
        saved_change: false,
        project: "",
        unsaved: 0,
        gate: Gate::default(),
        absent: None,
        failure: None,
        kind: TargetKind::Runtime,
    };
    let generated = bar(&facts);
    let generated_bar = serde_json::to_value(generated).expect("the generated bar");
    let expected = json!({
        "connected": connected,
        "runtimeId": status.get("runtime_id").cloned().unwrap_or(Value::Null),
        "state": status.get("state").cloned().unwrap_or(Value::Null),
        "held": !status.get("debug_hold").is_none_or(Value::is_null),
        "installed": facts.installed.identity(),
    });
    json!({
        "endpoint": ENDPOINT,
        "expected": expected,
        "bar": generated_bar,
    })
}

fn fleet_with_controller(status: &Value, controller: Option<Value>) -> CanvasFleet {
    let mut primary = answered(
        ENDPOINT,
        "Line 2",
        report("host:plc-02", "10.0.0.9", "line", "connected", &[]),
    );
    primary["control_status"] = json!({ "ok": status.clone() });
    let mut request = json!({ "primary": primary, "run_mode": "online" });
    if let Some(controller) = controller {
        request["controller"] = controller;
    }
    fleet_of(request)
}

fn control<'a>(node: &'a FleetRuntimeView, action: &str) -> Option<&'a RuntimeNodeControl> {
    node.controls
        .iter()
        .find(|control| control.action == action)
}

#[test]
fn controller_window_without_debug_drives_active_inspector() {
    // Specification 25 §5.1, §5.12 and §6.1: the sidebar's window connection and Rust bar drive the
    // active inspector even without a debugger. The shared session marks the runtime attached, so
    // its primary control is Disconnect; a `keeps_control` runtime shows Start, Stop, Debug and
    // Live Values with the bar's labels and states; Resume replaces Start while paused; End Debug
    // replaces Debug while a debug session is attached; the inspector's State row exposes the bar's
    // line once. A wrong implementation only attaches under a debugger, drops the program controls,
    // re-decides them, or shows the state twice.
    let running = status("running", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(&running, true, false, installed())),
    );
    let node = runtime(&fleet, "line");
    assert!(node.attached);
    assert_eq!(
        control(node, "runtimeDisconnect").map(|control| (control.kind, control.enabled)),
        Some(("primary", true))
    );
    assert!(control(node, "runtimeConnect").is_none());
    assert_eq!(
        control(node, "start").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled,
            control.reason.as_deref()
        )),
        Some((
            "controller",
            "Start",
            false,
            Some(controller_texts::IS_RUNNING)
        ))
    );
    assert_eq!(
        control(node, "stop").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled,
            control.reason.as_deref()
        )),
        Some(("controller", "Stop", true, None))
    );
    assert_eq!(
        control(node, "debug").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled,
            control.reason.as_deref()
        )),
        Some(("controller", "Debug", true, None))
    );
    assert_eq!(
        control(node, "liveValues").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled,
            control.reason.as_deref()
        )),
        Some(("controller", "Live Values", true, None))
    );
    assert_eq!(
        node.summary
            .iter()
            .filter(|row| row.label == graph_texts::ROW_STATE)
            .count(),
        1
    );
    assert_eq!(
        node.summary
            .iter()
            .find(|row| row.label == graph_texts::ROW_STATE)
            .map(|row| row.value.as_str()),
        Some("Connected · Running")
    );

    let start_json = serde_json::to_value(control(node, "start").expect("start")).expect("json");
    assert_eq!(start_json["action"], "start");
    assert_eq!(start_json["kind"], "controller");
    assert_eq!(start_json["label"], "Start");
    assert_eq!(start_json["enabled"].as_bool(), Some(false));
    assert_eq!(start_json["reason"], controller_texts::IS_RUNNING);
    let stop_json = serde_json::to_value(control(node, "stop").expect("stop")).expect("json");
    assert!(stop_json.get("reason").is_none());
}

#[test]
fn the_inspector_follows_pause_and_debug_attachment() {
    // A paused program resumes, and Debug only turns into End Debug for an attachment.
    let running = status("running", "keeps_control", true, "admin");
    let paused = status("paused", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &paused,
        Some(controller_projection(&paused, true, false, installed())),
    );
    let node = runtime(&fleet, "line");
    assert!(node.attached);
    assert_eq!(
        control(node, "resume").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled
        )),
        Some(("controller", "Resume", true))
    );
    assert!(control(node, "start").is_none());
    assert!(control(node, "stop").is_some_and(|control| control.enabled));

    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(&running, true, true, installed())),
    );
    let node = runtime(&fleet, "line");
    assert_eq!(
        control(node, "endDebug").map(|control| (
            control.kind,
            control.label.as_str(),
            control.enabled
        )),
        Some(("controller", "End Debug", true))
    );
    assert!(control(node, "debug").is_none());
}

#[test]
fn no_program_disables_start_and_keeps_the_bars_reasons() {
    // Specification 25 §5.1 and §6.1: an empty store disables Start with the bar's Download
    // guidance, keeps the state `Connected · Empty`, and leaves Stop and Debug disabled with the
    // bar's reasons. A wrong implementation lets Start run on an empty store or invents another
    // reason.
    let stopped = status("stopped", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &stopped,
        Some(controller_projection(
            &stopped,
            true,
            false,
            Installed::Empty,
        )),
    );
    let node = runtime(&fleet, "line");
    assert_eq!(
        control(node, "start").and_then(|control| control.reason.as_deref()),
        Some(controller_texts::NO_PROGRAM_INSTALLED)
    );
    assert_eq!(
        control(node, "stop").and_then(|control| control.reason.as_deref()),
        Some(controller_texts::IS_STOPPED)
    );
    assert_eq!(
        control(node, "debug").and_then(|control| control.reason.as_deref()),
        Some(controller_texts::DEBUG_NEEDS_PROGRAM)
    );
    assert!(control(node, "liveValues").is_some_and(|control| control.enabled));
    assert_eq!(
        node.summary
            .iter()
            .find(|row| row.label == graph_texts::ROW_STATE)
            .map(|row| row.value.as_str()),
        Some("Connected · Empty")
    );
}

#[test]
fn a_failed_program_lookup_disables_start_but_keeps_stop_available() {
    // Specification 25 §6.1: an unsuccessful `program.active` lookup disables Start with the
    // verification reason and never prevents Stop on a running program. A wrong implementation
    // enables Start without proof, or hides Stop after the failed lookup.
    let stopped = status("stopped", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &stopped,
        Some(controller_projection(
            &stopped,
            true,
            false,
            Installed::Unavailable,
        )),
    );
    let node = runtime(&fleet, "line");
    assert_eq!(
        control(node, "start").map(|control| (control.enabled, control.reason.as_deref())),
        Some((false, Some(controller_texts::INSTALLED_UNVERIFIED)))
    );
    assert_eq!(
        control(node, "stop").map(|control| (control.enabled, control.reason.as_deref())),
        Some((false, Some(controller_texts::IS_STOPPED)))
    );

    let running = status("running", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(
            &running,
            true,
            false,
            Installed::Unavailable,
        )),
    );
    let node = runtime(&fleet, "line");
    assert_eq!(
        control(node, "stop").map(|control| (control.enabled, control.reason.as_deref())),
        Some((true, None))
    );
}

#[test]
fn identity_mismatch_refuses_the_window_projection() {
    // Specification 25 §6.1: a connection is lost when the runtime answers with another
    // `runtime_id`. The stale bar must not attach the node, show Disconnect, or enable a program
    // control; the disconnected `keeps_control` node keeps both controls visible and disabled
    // until Connect.
    let projected = status("running", "keeps_control", true, "admin");
    let controller = controller_projection(&projected, true, false, installed());
    let actual = {
        let mut actual = projected.clone();
        actual["runtime_id"] = json!("another-runtime");
        actual
    };
    let fleet = fleet_with_controller(&actual, Some(controller));
    let node = runtime(&fleet, "line");
    assert!(!node.attached);
    assert_eq!(
        control(node, "runtimeConnect").map(|control| (control.kind, control.enabled)),
        Some(("primary", true))
    );
    assert!(control(node, "runtimeDisconnect").is_none());
    assert!(node
        .controls
        .iter()
        .filter(|control| control.kind == "controller")
        .all(|control| !control.enabled));
    assert_eq!(
        control(node, "start").and_then(|control| control.reason.as_deref()),
        Some(controller_texts::CONNECT_FIRST)
    );
    assert!(node
        .summary
        .iter()
        .all(|row| row.value != "Connected · Running"));
}

#[test]
fn selection_alone_does_not_attach_or_enable_program_controls() {
    // Specification 25 §5.1 and §6.1: selecting a target opens no session. A disconnected
    // `keeps_control` runtime stays un-attached, keeps Connect primary, and shows both program
    // controls, Debug and Live Values disabled with their reasons; the bar's `Disconnected` line
    // is shown beside the program's own state row.
    let running = status("running", "keeps_control", true, "admin");
    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(&running, false, false, installed())),
    );
    let node = runtime(&fleet, "line");
    assert!(!node.attached);
    assert_eq!(
        control(node, "runtimeConnect").map(|control| (control.kind, control.enabled)),
        Some(("primary", true))
    );
    assert!(control(node, "runtimeDisconnect").is_none());
    for action in ["start", "stop", "debug"] {
        assert_eq!(
            control(node, action).map(|control| (
                control.kind,
                control.enabled,
                control.reason.as_deref()
            )),
            Some(("controller", false, Some(controller_texts::CONNECT_FIRST))),
            "{action}"
        );
    }
    assert_eq!(
        control(node, "liveValues").map(|control| (
            control.kind,
            control.enabled,
            control.reason.as_deref()
        )),
        Some(("controller", false, Some(graph_texts::LIVE_VALUES_CONNECT)))
    );
    assert!(node.summary.iter().any(|row| {
        row.label == connection_texts::ROW_CONNECTION && row.value == controller_texts::DISCONNECTED
    }));
    assert!(node
        .summary
        .iter()
        .any(|row| { row.label == graph_texts::ROW_STATE && row.value.starts_with("Running") }));
}

#[test]
fn authorization_reasons_come_from_the_controller_bar() {
    // Specification 25 §5.1 and §6.1: a control whose role is too low stays visible but disabled,
    // with the bar's reason naming the required role and the connection's role. A wrong
    // implementation enables Resume or Stop for a Viewer or writes another reason.
    let paused = status("paused", "keeps_control", true, "viewer");
    let fleet = fleet_with_controller(
        &paused,
        Some(controller_projection(&paused, true, false, installed())),
    );
    let node = runtime(&fleet, "line");
    let resume = control(node, "resume").expect("Resume");
    assert_eq!(
        (resume.kind, resume.label.as_str(), resume.enabled),
        ("controller", "Resume", false)
    );
    assert!(
        resume
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("Operator") && reason.contains("Viewer")),
        "{:?}",
        resume.reason
    );
    let stop = control(node, "stop").expect("Stop");
    assert!(!stop.enabled);
    assert!(
        stop.reason
            .as_deref()
            .is_some_and(|reason| reason.contains("Admin") && reason.contains("Viewer")),
        "{:?}",
        stop.reason
    );
}

#[test]
fn debug_disabled_still_offers_program_control_and_live_values() {
    // Specification 25 §5.1 and §5.12: a connected runtime that reports debugging disabled still
    // provides its program controls and Live Values; only Debug is disabled with the bar's reason.
    let running = status("running", "keeps_control", false, "admin");
    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(&running, true, false, installed())),
    );
    let node = runtime(&fleet, "line");
    assert!(node.attached);
    assert!(control(node, "stop").is_some_and(|control| control.enabled));
    assert_eq!(
        control(node, "debug").map(|control| (control.enabled, control.reason.as_deref())),
        Some((false, Some(controller_texts::DEBUG_DISABLED)))
    );
    assert!(control(node, "liveValues").is_some_and(|control| control.enabled));
}

#[test]
fn legacy_process_runtime_keeps_remote_process_protection() {
    // Specification 25 §5.1 and §6.1: a legacy `process` runtime never gains Start or Stop from
    // the panel, even with a matching controller bar; its Connect/Disconnect session, Debug and
    // Live Values remain.
    let running = status("running", "process", true, "admin");
    let fleet = fleet_with_controller(
        &running,
        Some(controller_projection(&running, true, false, installed())),
    );
    let node = runtime(&fleet, "line");
    assert!(node.attached);
    assert!(control(node, "runtimeDisconnect").is_some());
    for action in ["start", "resume", "stop"] {
        assert!(control(node, action).is_none(), "{action}");
    }
    assert!(control(node, "debug").is_some_and(|control| control.enabled));
    assert!(control(node, "liveValues").is_some_and(|control| control.enabled));
}

#[test]
fn simulator_and_managed_runtime_keep_their_lifecycle_identity() {
    // Specification 25 §5.1, §5.12 and §5.15: the controller projection never replaces the
    // Simulator's or a managed runtime's lifecycle controls with Connect/Disconnect or program
    // controls. A wrong implementation projects window session ownership onto a process the
    // extension launches.
    let controller = |endpoint: &str, runtime_id: &str| {
        json!({
            "endpoint": endpoint,
            "expected": { "connected": true, "runtimeId": runtime_id },
            "bar": {
                "start": { "id": "start", "label": "Start", "enabled": false,
                           "reason": "The program is running." },
                "stop": { "id": "stop", "label": "Stop", "enabled": true },
                "debug": { "id": "debug", "label": "Debug", "enabled": true },
                "line": "Connected · Running"
            }
        })
    };
    let simulator_status = status("running", "keeps_control", true, "admin");
    let mut primary = answered(
        "unix:///tmp/trust-sim.sock",
        "Simulator",
        report("host:pc", "127.0.0.1", "line", "connected", &[]),
    );
    primary["control_status"] = json!({ "ok": simulator_status });
    let fleet = fleet_of(json!({
        "primary": primary,
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "simulator": { "running": true, "runtime_state": "running" },
        "run_mode": "online",
        "controller": controller("unix:///tmp/trust-sim.sock", "controller-1"),
    }));
    let simulator = runtime(&fleet, "Simulator");
    assert_eq!(
        control(simulator, "stopLocalSimulator").map(|control| (control.kind, control.enabled)),
        Some(("primary", true))
    );
    assert!(control(simulator, "runtimeDisconnect").is_none());
    assert!(simulator
        .controls
        .iter()
        .all(|control| control.kind != "controller"));

    let managed_status = status("running", "keeps_control", true, "admin");
    let mut primary = answered(
        ENDPOINT,
        "Feed",
        report("host:pc", "127.0.0.1", "line", "connected", &[]),
    );
    primary["control_status"] = json!({ "ok": managed_status });
    let fleet = fleet_of(json!({
        "primary": primary,
        "run_mode": "online",
        "managed": [{ "name": "Feed", "control_endpoint": ENDPOINT, "state": "running" }],
        "controller": controller(ENDPOINT, "controller-1"),
    }));
    let managed = runtime(&fleet, "Feed");
    assert!(managed.managed);
    assert_eq!(
        control(managed, "managedStop").map(|control| (control.kind, control.enabled)),
        Some(("primary", true))
    );
    assert!(control(managed, "runtimeDisconnect").is_none());
    assert!(managed
        .controls
        .iter()
        .all(|control| control.kind != "controller"));
}

#[test]
fn runtime_card_waits_for_confirmed_start_and_stop() {
    // Specification 25 §§5.12 and 6.1. The previous status is still true on the wire, but
    // presenting it alone contradicts the pending command in the inspector and sidebar.
    for (state, pending, word, confirmed) in [
        ("stopped", Process::Starting, "Starting", "Stopped"),
        ("running", Process::Stopping, "Stopping", "Running"),
    ] {
        let reply = status(state, "keeps_control", true, "admin");
        let mut projection = with_process(&reply, true, false, installed(), pending);
        let fleet = fleet_with_controller(&reply, Some(projection.clone()));
        let node = runtime(&fleet, "line");
        assert_eq!(node.state_word, word);
        assert_eq!(node.state_pill.word, word);
        assert!(!node.state_pill.live);
        assert!(
            node.hover.iter().any(|row| row.value == word),
            "{:?}",
            node.hover
        );
        projection["endpoint"] = json!("tcp://10.0.0.10:9901");
        let other = fleet_with_controller(&reply, Some(projection));
        assert_eq!(runtime(&other, "line").state_word, confirmed);
        let next = fleet_with_controller(
            &reply,
            Some(controller_projection(&reply, true, false, installed())),
        );
        assert_eq!(runtime(&next, "line").state_word, confirmed);
    }
}
