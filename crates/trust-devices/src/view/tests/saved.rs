//! What the project's files hold beside what the program runs with (specification 25 §5.6, "The project's
//! files and the running program"). Every sentence is taken from the table of §5.9 by hand.

use serde_json::{json, Value};
use trust_runtime::control::offline_comm_schema_json;

use super::fixtures::{
    answered, attached, configured_project, gathered, host, keeps_control, project, report,
    request, runtime, runtime_named, status, NOW_MS,
};
use crate::gather::{ProjectInputs, TargetReport};
use crate::request::RunMode;
use crate::targets::TargetOrigin;
use crate::view::project as project_view;
use crate::view::types::{Connection, DevicesView, Problem, Tone};

/// The control endpoint of the line's PLC.
const PLC: &str = "tcp://192.168.10.31:5680";

/// The PLC `Packing` with the endpoints that its program uses, and those that its files hold beside them.
fn packing(id: &str, endpoints: Vec<Value>, saved: Vec<Value>) -> TargetReport {
    let mut packing = runtime(id, "Packing", "connected", endpoints);
    packing["saved"] = Value::Array(saved);
    packing["control_endpoint"] = json!("tcp://0.0.0.0:5680");
    answered(
        TargetOrigin::Project,
        PLC,
        None,
        keeps_control(status("running", "admin")),
        report(
            "host:line-plc",
            "line-plc",
            &["192.168.10.31"],
            vec![packing],
        ),
    )
}

/// The view of the PLC beside the project whose runtime has `endpoints`.
fn view(plc: TargetReport, endpoints: Value) -> DevicesView {
    let mut configured = configured_project();
    configured["hosts"][0]["runtimes"][0]["endpoints"] = endpoints;
    let project = ProjectInputs {
        catalog: offline_comm_schema_json(None),
        ..project(configured)
    };
    let host = attached(host(RunMode::Online, PLC), PLC);
    project_view(&gathered(project, vec![plc]), &request(host), None, NOW_MS)
}

fn endpoint(runtime: &str, protocol: &str, health: &str, params: Value) -> Value {
    let mut endpoint = json!({
        "id": format!("endpoint:{runtime}:{protocol}"), "kind": "field", "protocol": protocol,
        "name": protocol, "address": params["address"], "role": "client", "health": health,
        "detail": "", "owned": true, "supports_test": true,
    });
    endpoint["params"] = params;
    endpoint
}

/// The OPC UA client of the PLC, which reads `variables` of the server `Boiler house`.
fn boiler(health: &str, variables: &[&str]) -> Value {
    let points: Vec<Value> = variables
        .iter()
        .map(|name| json!({ "var": name, "node_id": format!("ns=2;s={name}"), "type": "real" }))
        .collect();
    let server = json!({
        "name": "Boiler house", "endpoint_url": "opc.tcp://10.0.0.5:4840", "points": points,
    });
    endpoint(
        "plc-7",
        "opcua_client",
        health,
        json!({ "enabled": true, "connections": [server] }),
    )
}

fn shown<'a>(view: &'a DevicesView, protocol: &str) -> &'a Connection {
    let connections = &runtime_named(view, "Packing").connections;
    let mut shown = connections
        .iter()
        .filter(|shown| shown.protocol == protocol);
    shown
        .next()
        .unwrap_or_else(|| panic!("the {protocol} connection"))
}

fn problem(connection: &Connection) -> &Problem {
    connection.inspector.problem.as_ref().expect("a hint")
}

/// The panel lists the variables that the user chose, says that they are not in use yet and offers the
/// restart, while the card goes on to say that the server is connected. Catches the list of before the
/// save, from which the next choice of variables would start, and which the project then refuses.
#[test]
fn a_device_shows_what_was_saved_and_what_it_waits_for() {
    let running = boiler("connected", &["Temperature"]);
    let saved = boiler("configured_policy", &["Temperature", "Pressure"]);
    let view = view(
        packing("plc-7", vec![running], vec![saved.clone()]),
        json!([]),
    );
    let server = shown(&view, "opcua_client");
    assert_eq!(
        (server.state.word.as_str(), server.state.tone),
        ("Connected", Tone::Ok)
    );
    let variables: Vec<&str> = server
        .inspector
        .sections
        .iter()
        .filter(|section| section.heading.as_deref() == Some("Variables"))
        .flat_map(|section| &section.rows)
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(variables, ["Temperature", "Pressure"]);
    assert_eq!(
        server.params,
        Some(saved["params"]["connections"][0].clone())
    );
    let hint = problem(server);
    assert_eq!(
        (hint.title.as_str(), hint.text.as_deref(), hint.tone),
        (
            "Saved, not in use yet",
            Some(
                "The runtime Packing keeps running with its current settings until you restart it."
            ),
            Tone::Neutral
        )
    );
    assert_eq!(hint.fix[0].id, "restart");
}

/// A device in trouble keeps its problem, so that the canvas still counts it. The user may have corrected
/// it already, so the restart comes first. Catches a fault that a save hides, and a corrected address
/// that seems to change nothing.
#[test]
fn a_device_in_trouble_says_that_a_correction_waits() {
    let running = boiler("error", &["Temperature"]);
    let saved = boiler("configured_policy", &["Temperature", "Pressure"]);
    let view = view(packing("plc-7", vec![running], vec![saved]), json!([]));
    let server = shown(&view, "opcua_client");
    assert_eq!(server.state.tone, Tone::Error);
    let trouble = problem(server);
    assert_ne!(trouble.title, "Saved, not in use yet");
    assert_eq!(
        trouble.text.as_deref(),
        Some(
            "Saved, not in use yet. The runtime Packing keeps running with its current settings until \
             you restart it."
        )
    );
    assert_eq!(trouble.fix[0].id, "restart");
    assert_eq!(view.summary.faults, 1, "it is still a fault");
}

/// A run target with a copy of the project: what only the project here holds comes to it with the next
/// download, a changed device as well as a new one. What belongs to its computer may differ for good.
/// Catches a `Restart` that changes nothing there, and a hint that never goes away.
#[test]
fn a_run_target_with_a_copy_waits_for_the_download() {
    let meter = |address: &str| json!({ "address": address, "unit_id": 1 });
    let page = |listen: &str| json!({ "enabled": true, "listen": listen });
    let view = view(
        packing(
            "RESOURCE",
            vec![
                endpoint(
                    "RESOURCE",
                    "modbus_tcp",
                    "connected",
                    meter("192.168.10.60:502"),
                ),
                endpoint("RESOURCE", "web", "connected", page("0.0.0.0:80")),
            ],
            Vec::new(),
        ),
        json!([
            endpoint(
                "RESOURCE",
                "modbus_tcp",
                "configured_policy",
                meter("192.168.10.61:502")
            ),
            endpoint(
                "RESOURCE",
                "web",
                "configured_policy",
                page("127.0.0.1:8080")
            ),
            endpoint(
                "RESOURCE",
                "mqtt",
                "configured_policy",
                json!({ "broker": "10.0.0.3:1883" })
            ),
        ]),
    );
    let waits = Some("The runtime Packing gets a saved change with the next download.");
    for (protocol, word) in [("modbus_tcp", "Connected"), ("mqtt", "Not active yet")] {
        let device = shown(&view, protocol);
        assert_eq!(device.state.word, word, "{protocol}");
        let hint = problem(device);
        assert_eq!(hint.title, "Saved, not in use yet", "{protocol}");
        assert_eq!(hint.text.as_deref(), waits, "{protocol}");
        // Its program runs, and only one that stands still takes a download (§6.1).
        let buttons = hint.fix.iter().map(|fix| (fix.label.as_str(), fix.enabled));
        assert_eq!(
            buttons.collect::<Vec<_>>(),
            [("Download", false)],
            "{protocol}"
        );
    }
    assert_eq!(
        shown(&view, "mqtt").detail.as_deref(),
        waits,
        "the list says the same as the panel"
    );
    assert_eq!(
        shown(&view, "modbus_tcp").params,
        Some(meter("192.168.10.61:502"))
    );
    assert_eq!(shown(&view, "web").inspector.problem, None);
}

/// `Turn off` and `Turn on` count on the card at once, and the panel says what the running program still
/// waits for (§5.3). Catches a device that reads `Connected` after somebody turned it off, whose button
/// `Turn off` stays, so that nobody can turn it on again; and a service that is on at the computer of a run
/// target and off here, which is nobody's mistake (§5.9, row 4).
#[test]
fn a_device_is_off_as_soon_as_its_files_say_so() {
    let meter = |health: &str| {
        let params = json!({ "address": "192.168.10.60:502", "unit_id": 1 });
        endpoint("RESOURCE", "modbus_tcp", health, params)
    };
    let still_used = || {
        let mut meter = meter("disabled");
        meter["live"] = json!({ "in_use": true });
        meter
    };
    let client = |health: &str| {
        let mut client = boiler(health, &["Temperature"]);
        client["id"] = json!("endpoint:RESOURCE:opcua_client");
        client
    };
    let page = |health: &str, on: bool| {
        endpoint(
            "RESOURCE",
            "web",
            health,
            json!({ "enabled": on, "listen": "0.0.0.0:80" }),
        )
    };
    let restart = Some((
        "The runtime Packing keeps running with its current settings until you restart it.",
        "Restart",
    ));
    let download = Some((
        "The runtime Packing gets a saved change with the next download.",
        "Download",
    ));
    let (off, on) = ("Turned off", "Not active yet");
    let none = Vec::new;
    // What the program runs with, what the runtime's own files hold beside it, what the project here holds.
    for (runs, there, here, word, waits) in [
        // The project turned it off, or on, and the copy at the runtime does not know it yet.
        (meter("connected"), none(), meter("disabled"), off, download),
        (
            meter("disabled"),
            none(),
            meter("configured_policy"),
            on,
            download,
        ),
        // Both turned it off, and the program goes on with it.
        (still_used(), none(), meter("disabled"), off, restart),
        (
            client("connected"),
            vec![client("disabled")],
            client("disabled"),
            off,
            restart,
        ),
        // Both turned it on again.
        (
            client("disabled"),
            vec![client("configured_policy")],
            client("configured_policy"),
            on,
            restart,
        ),
        // It is off everywhere.
        (meter("disabled"), none(), meter("disabled"), off, None),
    ] {
        let case = format!("{runs} here {}", here["health"]);
        let protocol = runs["protocol"].as_str().expect("a protocol").to_owned();
        let view = view(packing("RESOURCE", vec![runs], there), json!([here]));
        let device = shown(&view, &protocol);
        assert_eq!(device.state.word, word, "{case}");
        let hint = device.inspector.problem.as_ref().map(|hint| {
            assert_eq!(hint.title, "Saved, not in use yet", "{case}");
            (
                hint.text.as_deref().unwrap_or_default(),
                hint.fix[0].label.as_str(),
            )
        });
        assert_eq!(hint, waits, "{case}");
        let mut offered = device
            .inspector
            .primary
            .iter()
            .chain(&device.inspector.secondary);
        let switch = if word == off { "enable" } else { "disable" };
        assert!(
            offered.any(|action| action.id == switch),
            "{case}: {switch}"
        );
    }
    let there = packing("RESOURCE", vec![page("connected", true)], none());
    let view = view(there, json!([page("disabled", false)]));
    let web = shown(&view, "web");
    assert_ne!(web.state.word, off, "it is on where it runs");
    assert_eq!(web.inspector.problem, None);
}
