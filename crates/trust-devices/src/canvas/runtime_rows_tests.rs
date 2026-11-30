//! A runtime node of the canvas (specification 25 §5.15): its band's word and its inspector's rows
//! are the panel's card's, worded by the panel's rules (§5.2) from the facts the canvas sends, and
//! the simulator's Mode names its speed words while it runs (specification 35 B9.2). Every
//! expected value is worked out by hand from the specification.

use serde_json::{json, Value};

use super::tests::{answered, endpoint, fleet_of, runtime};
use super::FleetRuntimeView;
use crate::texts::graph as graph_texts;

/// The sentence a runtime that answers gives as its detail.
const ANSWERED: &str = "Runtime answered fleet.topology from its control channel.";

/// A `fleet.topology` report of one computer `host` running the runtime `name` in `mode` with
/// `health` and the connections `endpoints`.
fn report(host: &str, name: &str, mode: &str, health: &str, endpoints: &[Value]) -> Value {
    json!({
        "schema_version": 3,
        "hosts": [{
            "host_id": host, "hostname": host, "arch": "x86_64", "os": "linux", "ips": ["10.0.0.5"],
            "containers": [],
            "runtimes": [{
                "runtime_id": "RESOURCE", "name": name, "mode": mode, "cycle_ms": 10,
                "health": health, "detail": ANSWERED, "source": "self", "endpoints": endpoints,
            }],
        }],
        "links": [], "shared": [], "external": [],
    })
}

/// `runtime`, a canvas runtime as `answered` gives it, with the `status` answer that names its
/// program's `state`.
fn with_status(mut runtime: Value, state: &str) -> Value {
    runtime["control_status"] = json!({ "ok": { "state": state } });
    runtime
}

/// The inspector's rows of `runtime`, each as its label and value.
fn rows(runtime: &FleetRuntimeView) -> Vec<(&str, &str)> {
    runtime
        .summary
        .iter()
        .map(|row| (row.label.as_str(), row.value.as_str()))
        .collect()
}

/// The value of the row `label`, when `runtime` has it.
fn value<'a>(runtime: &'a FleetRuntimeView, label: &str) -> Option<&'a str> {
    rows(runtime)
        .into_iter()
        .find(|(row, _)| *row == label)
        .map(|(_, value)| value)
}

#[test]
fn a_runtime_node_words_its_state_and_rows_as_the_panel_does() {
    // Specification 25 §5.2 and §5.15: a runtime whose `status` says its program runs reads
    // `Running`, never its health word `connected`; its State row adds the detail; its rows are
    // the panel's: State, Run target, its address as host and port, and its connections counted
    // under `Connections`. An online runtime's mode has no word, so it has no Mode row. A wrong
    // implementation shows the health word, keeps the canvas's own `Endpoints` row, or drops the
    // address.
    let fleet = fleet_of(json!({
        "primary": with_status(answered("tcp://10.0.0.5:9901", "Line 1", report(
            "host:plc-01", "line", "online", "connected",
            &[
                endpoint("endpoint:RESOURCE:modbus_tcp:0", "modbus_tcp", "Drive", "connected", "Polling."),
                endpoint("endpoint:RESOURCE:mqtt:0", "mqtt", "Broker", "connected", "Up."),
            ],
        )), "running"),
        "run_mode": "online",
    }));
    let line = runtime(&fleet, "line");
    assert_eq!(line.state_word, "Running");
    assert_eq!(
        rows(line),
        vec![
            (
                "State",
                "Running · Runtime answered fleet.topology from its control channel."
            ),
            ("Run target", "Not selected"),
            ("Address", "10.0.0.5:9901"),
            ("Connections", "2"),
        ]
    );
}

#[test]
fn the_simulator_names_its_speed_words_only_while_it_runs() {
    // Specification 35 B9.2: the canvas shows the speed words the runtime gives, `Simulation ×7 of
    // ×10` behind its configured speed; at 1× the runtime gives none and the mode is `Simulator`;
    // a stopped simulator shows no speed, whatever its last read said. The simulator's node names
    // no address, as it is started and stopped and never connected to, and the session selects it
    // as the run target (specification 25 §5.1). A wrong implementation drops the speed, shows it
    // on a stopped simulator, or words the mode itself.
    let simulator = |speed: &str| {
        fleet_of(json!({
            "primary": answered("unix:///tmp/trust-sim.sock", "Simulator",
                report("host:pc", "line", "simulate", "simulate", &[])),
            "simulator_endpoint": "unix:///tmp/trust-sim.sock",
            "simulator": { "running": true, "runtime_state": "running", "speed_text": speed },
            "session": { "run_target": "simulator" },
        }))
    };
    let behind = simulator("×7 of ×10");
    let running = runtime(&behind, "Simulator");
    assert_eq!(running.state_word, "Running");
    assert_eq!(
        rows(running),
        vec![
            (
                "State",
                "Running · Runtime answered fleet.topology from its control channel."
            ),
            ("Run target", "Selected"),
            ("Mode", "Simulation ×7 of ×10"),
            ("Connections", "0"),
        ]
    );
    let real_time = simulator("");
    assert_eq!(
        value(runtime(&real_time, "Simulator"), "Mode"),
        Some("Simulator")
    );

    // Nothing reports the project's runtime, so the canvas draws the simulator, stopped until the
    // user starts it (specification 25 §5.6).
    let stopped = fleet_of(json!({
        "simulator": { "running": false, "runtime_state": "stopped", "speed_text": "×10" },
    }));
    let drawn = runtime(&stopped, "Simulator");
    assert_eq!(drawn.state_word, "Stopped");
    assert_eq!(value(drawn, "Mode"), Some("Simulator"));
    assert_eq!(
        value(drawn, "State"),
        Some("Stopped · Stopped — start the simulator to run it.")
    );
}

#[test]
fn a_peer_that_is_not_reached_says_why_in_its_state() {
    // Specification 25 §5.1 and §5.2: a runtime that refused the token reads `Authentication
    // failed`, with the recovery in its State row; one that nothing answered is `Unknown`, never
    // `Stopped`; each keeps its configured address. A wrong implementation shows both as the
    // health word `Error` or `Unknown`, or drops the recovery text.
    let fleet = fleet_of(json!({
        "peers": [
            { "endpoint": "tcp://10.0.0.9:9901", "label": "Missing", "status": "auth_failed", "auth_failure_kind": "missing" },
            { "endpoint": "tcp://10.0.0.8:9901", "label": "Line 2", "status": "online_unreachable" },
        ],
    }));
    let missing = runtime(&fleet, "Missing");
    assert_eq!(missing.state_word, graph_texts::AUTHENTICATION_FAILED);
    assert_eq!(
        value(missing, "State"),
        Some("Authentication failed · No auth token provided — this runtime requires one.")
    );
    assert_eq!(value(missing, "Address"), Some("10.0.0.9:9901"));
    let unreached = runtime(&fleet, "Line 2");
    assert_eq!(unreached.state_word, "Unknown");
    assert_eq!(
        value(unreached, "State"),
        Some(
            "Unknown · Configured endpoint not reachable — open it in Devices & Connections to \
             connect or diagnose."
        )
    );
    assert_eq!(value(unreached, "Address"), Some("10.0.0.8:9901"));
}

#[test]
fn a_managed_runtime_reads_its_lifecycle_and_a_contained_one_names_its_container() {
    // Specification 25 §5.1: a runtime that this computer manages reads its lifecycle, `Starting`
    // while it starts; specification 25 §5.2: a runtime in a container names the container in its
    // last row. A wrong implementation shows the managed runtime's health word `Pending`, or
    // leaves the container out.
    let managed = fleet_of(json!({
        "run_mode": "online",
        "managed": [{ "name": "lab", "control_endpoint": "", "state": "starting" }],
    }));
    let lab = runtime(&managed, "lab");
    assert_eq!(lab.state_word, "Starting");
    assert_eq!(
        value(lab, "State"),
        Some("Starting · Starting managed local runtime…")
    );

    let mut boxed = report("host:plc-01", "line", "online", "connected", &[]);
    let line = boxed["hosts"][0]["runtimes"][0].take();
    boxed["hosts"][0]["runtimes"] = json!([]);
    boxed["hosts"][0]["containers"] = json!([{
        "container_id": "c1", "name": "plc-box", "image": "trust/runtime:0.44", "status": "running",
        "runtimes": [line],
    }]);
    let contained = fleet_of(json!({
        "primary": answered("tcp://10.0.0.5:9901", "Line 1", boxed),
        "run_mode": "online",
    }));
    let line = runtime(&contained, "line");
    assert_eq!(rows(line).last().copied(), Some(("Container", "plc-box")));
}

#[test]
fn a_runtime_node_takes_its_state_from_the_runtimes_status_not_its_health() {
    // Specification 25 §5.5: a runtime becomes running only from lifecycle evidence. A runtime
    // reports the health `connected` whenever it answers `fleet.topology` without a fault, whatever
    // its program does, so the canvas words its card from its `status` answer, as the panel does:
    // a stopped program reads `Stopped` and a program held at a breakpoint `Paused`, neither green,
    // although both runtimes answer with `connected`. A wrong implementation words the card from
    // the health and shows a stopped PLC as `Running`.
    let line = |state: &str| {
        let fleet = fleet_of(json!({
            "peers": [with_status(
                answered("tcp://10.0.0.7:9901", "Line 2", report("host:plc-02", "line", "online", "connected", &[])),
                state,
            )],
            "run_mode": "online",
        }));
        let view = runtime(&fleet, "line");
        (
            view.state_word.clone(),
            value(view, "State").map(str::to_owned),
        )
    };
    assert_eq!(
        line("stopped"),
        (
            "Stopped".to_owned(),
            Some("Stopped · Runtime answered fleet.topology from its control channel.".to_owned())
        )
    );
    assert_eq!(line("paused").0, "Paused");
    assert_eq!(line("running").0, "Running");
}

#[test]
fn a_running_remote_runtime_never_shows_the_simulators_speed() {
    // Specification 35 B9.2 and 25 §5.15: the Mode row names the simulator's speed words only on
    // the simulator's own node. A runtime on another computer that runs while the extension holds
    // speed words from the simulator keeps its own mode, which for an online runtime has no word
    // and so no Mode row. A wrong implementation shows `Simulation ×10` on every running runtime.
    let fleet = fleet_of(json!({
        "primary": with_status(
            answered("tcp://10.0.0.5:9901", "Line 1", report("host:plc-01", "line", "online", "connected", &[])),
            "running",
        ),
        "run_mode": "online",
        "simulator": { "running": true, "runtime_state": "running", "speed_text": "×10" },
    }));
    let line = runtime(&fleet, "line");
    assert_eq!(line.state_word, "Running");
    assert_eq!(value(line, "Mode"), None);
    assert!(
        rows(line)
            .iter()
            .all(|(_, value)| !value.contains("Simulation")),
        "{:?}",
        rows(line)
    );
}

/// The open project's configuration as `trust-runtime comm topology` reads it: the runtime `line`
/// at `tcp://10.0.0.5:9901`, which the configuration alone cannot say runs.
fn configured_project() -> Value {
    json!({
        "schema_version": 4,
        "hosts": [{
            "host_id": "host:line-pc", "hostname": "line-pc", "arch": "x86_64", "os": "linux",
            "ips": ["127.0.0.1"], "containers": [], "source": "config",
            "runtimes": [{
                "runtime_id": "RESOURCE", "name": "line", "control_endpoint": "tcp://10.0.0.5:9901",
                "mode": "stopped", "cycle_ms": 100, "health": "configured_policy",
                "detail": "Configured in project files; runtime is not running.", "source": "config",
                "endpoints": [],
            }],
        }],
        "links": [], "shared": [], "external": [],
    })
}

#[test]
fn the_projects_runtime_reads_its_targets_probe_never_stopped() {
    // Specification 25 §5.5 and §5.15: the canvas sends the project's run target with its probe
    // also when nothing answers there, and the project's configured runtime is worded by it as the
    // panel words it: `Unknown` with the probe's finding while its target does not answer, and
    // `Authentication failed` after a refused token, never the `Stopped` that its configuration's
    // word `configured_policy` rolls up to. In simulate mode the run target's probe says nothing:
    // the project's runtime is the simulator, stopped until the user starts it. A wrong
    // implementation draws a PLC that may well run as `Stopped`.
    let drawn = |primary: Value, run_mode: &str, name: &str| {
        let fleet = fleet_of(json!({
            "project": configured_project(),
            "primary": primary,
            "run_mode": run_mode,
        }));
        let view = runtime(&fleet, name);
        (
            view.state_word.clone(),
            value(view, "State").map(str::to_owned),
        )
    };
    let unreachable = json!({ "endpoint": "tcp://10.0.0.5:9901", "label": "Line 1", "status": "online_unreachable" });
    assert_eq!(
        drawn(unreachable, "online", "line"),
        (
            "Unknown".to_owned(),
            Some(
                "Unknown · Configured endpoint not reachable — open it in Devices & Connections \
                 to connect or diagnose."
                    .to_owned()
            )
        )
    );
    let refused = json!({
        "endpoint": "tcp://10.0.0.5:9901", "label": "Line 1", "status": "auth_failed",
        "auth_failure_kind": "rejected",
    });
    assert_eq!(
        drawn(refused, "online", "line").0,
        graph_texts::AUTHENTICATION_FAILED
    );
    let simulate = json!({ "endpoint": "", "label": "Simulator", "status": "simulate" });
    assert_eq!(drawn(simulate, "simulate", "Simulator").0, "Stopped");
    // No control endpoint in use: nothing reads its status, and the State row says so.
    let off = json!({ "endpoint": "", "label": "Line 1", "status": "missing_endpoint" });
    assert_eq!(
        drawn(off, "online", "line"),
        (
            "Status unavailable".to_owned(),
            Some(
                "Status unavailable · No control endpoint is in use, so its status is not read."
                    .to_owned()
            )
        )
    );
}

#[test]
fn a_simulator_held_at_a_breakpoint_reads_paused() {
    // Specification 25 §5.5 and §5.15: the simulator's own `status` answer names its state, also
    // where its node names no endpoint (§5.1): held at a breakpoint, it reads `Paused`, not the
    // `Running` that its report's health would give. A wrong implementation looks the answer up
    // by the node's endpoint, which the canvas hides, and words the simulator by its health.
    let fleet = fleet_of(json!({
        "primary": with_status(
            answered("unix:///tmp/trust-sim.sock", "Simulator",
                report("host:pc", "line", "simulate", "simulate", &[])),
            "paused",
        ),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "simulator": { "running": true, "runtime_state": "running" },
        "session": { "run_target": "simulator" },
    }));
    let simulator = runtime(&fleet, "Simulator");
    assert_eq!(simulator.state_word, "Paused");
    assert_eq!(
        value(simulator, "Address"),
        None,
        "the node still names no address"
    );
}

#[test]
fn a_runtime_that_only_another_runtime_names_reads_status_unavailable() {
    // Specification 25 §5.5: a runtime becomes running only from lifecycle evidence. The project's
    // runtime `line` answers `status` (it runs) and its `fleet.topology` also names `press`, which
    // nothing asked: `press`'s health `connected` says only that `line` sees it, so it reads
    // `Status unavailable`, as the panel's card does. A wrong implementation words `press` by that
    // health and draws a PLC nobody asked as a green `Running`.
    let mut seen = report("host:plc-01", "line", "online", "connected", &[]);
    let mut press = seen["hosts"][0]["runtimes"][0].clone();
    press["runtime_id"] = json!("PRESS");
    press["name"] = json!("press");
    press["control_endpoint"] = json!("tcp://10.0.0.6:9901");
    seen["hosts"][0]["runtimes"]
        .as_array_mut()
        .expect("the report's runtimes")
        .push(press);
    let fleet = fleet_of(json!({
        "primary": with_status(answered("tcp://10.0.0.5:9901", "Line 1", seen), "running"),
        "run_mode": "online",
    }));
    assert_eq!(runtime(&fleet, "line").state_word, "Running");
    let press = runtime(&fleet, "press");
    assert_eq!(press.state_word, "Status unavailable");
    // A search starts only from a runtime the extension is attached to or whose program runs (§2).
    assert!(runtime(&fleet, "line").discovery.ready);
    assert!(!press.discovery.ready);
    assert_eq!(
        press.discovery.reason.as_deref(),
        Some("Start or connect press before scanning from it.")
    );
}
