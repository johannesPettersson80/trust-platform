//! The inspector's form of a connection that the open project's files configure shows and edits
//! the parameters that the files hold, and says so while the running runtime runs other settings
//! for it (specification 25 §5.9; checklist G555); a secret that the files hold, which it shows as
//! `<redacted>`, stays stored through its Save (checklist G578). Every expected value is written
//! out from the project's files and the runtime's reports below.

use std::fmt::Write as _;

use serde_json::{json, Value};

use super::save_tests::{form_values, project, save};
use super::tests::{
    act_json, answered, catalog, endpoint, fleet_of, report, result, runtime as named, runtimes,
};
use super::CanvasFleet;
use crate::test_project::{runtime_toml, TempFolder};
use crate::texts::forms as form_texts;

/// What the form says above its fields while the running runtime runs other settings
/// (specification 25 §5.9).
const RUNS_OTHER_SETTINGS: &str = "The running runtime runs other settings for this connection \
    than the project's files hold. Save writes the settings below into the project's files; Apply \
    to running runtime applies them to the running runtime.";

/// A connection's parameters: its address and unit.
fn coupler(address: &str, unit_id: impl Into<Value>) -> Value {
    json!({ "address": address, "unit_id": unit_id.into() })
}

/// A project of the runtime `line` whose `io.toml` holds a Modbus TCP coupler for each of `units`,
/// at `10.0.0.1:502`, `10.0.0.2:502` and so on.
fn project_of(label: &str, units: &[u8]) -> TempFolder {
    let mut io = String::new();
    for (index, unit) in units.iter().enumerate() {
        writeln!(
            io,
            "[[io.drivers]]\nname = \"modbus-tcp\"\n\
             params = {{ address = \"10.0.0.{}:502\", unit_id = {unit} }}\n",
            index + 1
        )
        .expect("write io.toml's text");
    }
    let project = project(label, &io);
    project.write(
        "runtime.toml",
        &runtime_toml("line", "unix:///tmp/trust-canvas-form-params.sock", None),
    );
    project
}

/// The canvas of `project` while the simulator runs it and reports a Modbus TCP connection with
/// each of `running`'s parameters, numbered as every runtime numbers them; when `running` is
/// `None`, the canvas of the project online with no runtime answering, which draws the project's
/// stopped runtime by its name.
fn canvas(project: &TempFolder, running: Option<&[Value]>) -> CanvasFleet {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let Some(running) = running else {
        return fleet_of(json!({ "project": configured, "run_mode": "online" }));
    };
    let this_computer = configured["hosts"][0]["host_id"]
        .as_str()
        .expect("the host of the project's configuration")
        .to_owned();
    let endpoints: Vec<Value> = running
        .iter()
        .enumerate()
        .map(|(index, params)| {
            let id = match index {
                0 => "endpoint:RESOURCE:modbus_tcp".to_owned(),
                _ => format!("endpoint:RESOURCE:modbus_tcp:{index}"),
            };
            let mut reported = endpoint(
                &id,
                "modbus_tcp",
                &format!("Modbus {}", index + 1),
                "connected",
                "Polling.",
            );
            reported["params"] = params.clone();
            reported
        })
        .collect();
    fleet_of(json!({
        "project": configured,
        "primary": answered("unix:///tmp/trust-sim.sock", "Simulator",
            report(&this_computer, "10.0.0.2", "line", "connected", &endpoints)),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "run_mode": "simulate",
    }))
}

/// The canvas of `project` while a board, host `plc-01`, answers at the project's control endpoint
/// under the project's runtime ID `line`, with a Modbus TCP connection that runs `running`.
fn board_canvas(project: &TempFolder, running: Value) -> CanvasFleet {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let mut connection = endpoint(
        "endpoint:line:modbus_tcp",
        "modbus_tcp",
        "Modbus 1",
        "connected",
        "Polling.",
    );
    connection["params"] = running;
    let mut board = report(
        "host:plc-01",
        "10.0.0.5",
        "line",
        "connected",
        &[connection],
    );
    board["hosts"][0]["runtimes"][0]["runtime_id"] = json!("line");
    fleet_of(json!({
        "project": configured,
        "primary": answered("tcp://10.0.0.5:9901", "PLC 01", board),
        "run_mode": "online",
    }))
}

/// The JSON of each Modbus TCP connection of the runtime `runtime` on `fleet`, as the canvas sends
/// it to the inspector.
fn drawn(fleet: &CanvasFleet, runtime: &str) -> Vec<Value> {
    named(fleet, runtime)
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.protocol == "modbus_tcp")
        .map(|endpoint| serde_json::to_value(endpoint).expect("the connection's JSON"))
        .collect()
}

/// The parameters that the inspector's form shows of `node` and what it says above them.
fn form_of(node: &Value) -> (&Value, &Value) {
    (&node["formParams"], &node["formNote"])
}

/// Each Modbus TCP coupler of the project's `io.toml`: its address and unit.
fn couplers(project: &TempFolder) -> Vec<(String, i64)> {
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is TOML");
    io["io"]["drivers"]
        .as_array()
        .expect("the drivers")
        .iter()
        .map(|driver| {
            (
                driver["params"]["address"]
                    .as_str()
                    .expect("an address")
                    .to_owned(),
                driver["params"]["unit_id"].as_integer().expect("a unit"),
            )
        })
        .collect()
}

#[test]
fn the_form_edits_the_settings_that_the_projects_files_hold_while_the_runtime_runs_others() {
    // Specification 25 §5.9 (checklist G555). The project's files hold the first coupler with unit
    // 5 and the second with unit 2; the running runtime runs the first with unit 7, which the node
    // shows, and the second with `2.0`, the same setting. The first one's form shows unit 5 and
    // says that the runtime runs other settings; the second one's shows unit 2 and says nothing.
    // The first one's form, saved with a new address, keeps unit 5 in the project's files. A wrong
    // implementation fills the form with the runtime's unit 7, so that the Save writes 7 over the
    // project's 5, or says nothing while the runtime runs other settings, or says so for `2.0`.
    let project = project_of("canvas-form-files", &[5, 2]);
    let fleet = canvas(
        &project,
        Some(&[coupler("10.0.0.1:502", 7), coupler("10.0.0.2:502", 2.0)]),
    );
    let nodes = drawn(&fleet, "Simulator");
    assert_eq!(nodes.len(), 2, "{nodes:?}");
    assert_eq!(nodes[0]["params"], coupler("10.0.0.1:502", 7));
    assert_eq!(
        form_of(&nodes[0]),
        (&coupler("10.0.0.1:502", 5), &json!(RUNS_OTHER_SETTINGS))
    );
    assert_eq!(form_texts::RUNS_OTHER_SETTINGS, RUNS_OTHER_SETTINGS);
    assert_eq!(
        form_of(&nodes[1]),
        (&coupler("10.0.0.2:502", 2), &Value::Null)
    );

    let unit = nodes[0]["formParams"]["unit_id"].to_string();
    let saved = save(
        &project,
        json!({
            "action": "upsert",
            "values": form_values("modbus_tcp", &[("address", "10.0.0.9:502"), ("unit_id", &unit)]),
            "connection": nodes[0]["id"],
            "project": true,
            "expected_params": nodes[0]["params"],
            "project_params": nodes[0]["projectParams"],
        }),
    );
    assert!(saved.applied, "{saved:?}");
    assert_eq!(
        couplers(&project),
        [
            ("10.0.0.9:502".to_owned(), 5),
            ("10.0.0.2:502".to_owned(), 2)
        ]
    );
}

#[test]
fn a_connection_that_the_projects_files_do_not_hold_shows_what_the_runtime_runs() {
    // Specification 25 §5.9. The project's files hold one coupler with unit 5, which the running
    // runtime runs with the same settings, and the runtime runs a second one that the files do not
    // hold: the first one's form shows the files' unit 5 and says nothing, and the second one's
    // shows the runtime's parameters and says nothing. With no runtime running, the project's
    // coupler shows the files' parameters and says nothing. A wrong implementation shows a
    // connection that the files do not hold with no parameters, or says that a runtime runs other
    // settings when it runs the files' or when none runs.
    let project = project_of("canvas-form-runtime-only", &[5]);
    let running = canvas(
        &project,
        Some(&[coupler("10.0.0.1:502", 5), coupler("10.0.0.3:502", 3)]),
    );
    let nodes = drawn(&running, "Simulator");
    assert_eq!(nodes.len(), 2, "{nodes:?}");
    assert_eq!(
        form_of(&nodes[0]),
        (&coupler("10.0.0.1:502", 5), &Value::Null)
    );
    assert_eq!(nodes[1]["projectParams"], Value::Null);
    assert_eq!(
        form_of(&nodes[1]),
        (&coupler("10.0.0.3:502", 3), &Value::Null)
    );

    let stopped = canvas(&project, None);
    let nodes = drawn(&stopped, "line");
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(
        form_of(&nodes[0]),
        (&coupler("10.0.0.1:502", 5), &Value::Null)
    );
}

#[test]
fn a_board_that_runs_the_project_edits_the_settings_that_its_files_hold() {
    // Specification 25 §5.6 and §5.9 (checklist G557). A board, host `plc-01`, answers at the
    // project's control endpoint under the project's runtime ID `line` and runs the coupler with
    // unit 7, while the project's files hold unit 5, as after a Save that is not deployed yet. The
    // canvas draws the project's runtime once, the board's, and its coupler's form shows the files'
    // unit 5 and says that the runtime runs other settings; the form, saved with a new address,
    // keeps unit 5 in the project's files. The board's frame is headed by its address, never `This
    // computer` (§5.5). A wrong implementation draws a stopped `line` on this computer beside the
    // board's, heads the board `This computer`, or fills the board's form with the board's unit 7,
    // whose Save is refused as a changed connection.
    let project = project_of("canvas-form-board", &[5]);
    let fleet = board_canvas(&project, coupler("10.0.0.1:502", 7));
    let names: Vec<&str> = runtimes(&fleet)
        .iter()
        .map(|runtime| runtime.name.as_str())
        .collect();
    assert_eq!(names, ["line"]);
    let headings: Vec<&str> = fleet
        .hosts
        .iter()
        .map(|host| host.hostname.as_str())
        .collect();
    assert_eq!(headings, ["This computer", "Computer 10.0.0.5"]);
    assert!(fleet.hosts[0].local_setup);
    assert_eq!(fleet.hosts[0].runtime_count, 0);
    assert_eq!(fleet.hosts[1].runtime_count, 1);
    let nodes = drawn(&fleet, "line");
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0]["project"], json!(true));
    assert_eq!(nodes[0]["params"], coupler("10.0.0.1:502", 7));
    assert_eq!(
        form_of(&nodes[0]),
        (&coupler("10.0.0.1:502", 5), &json!(RUNS_OTHER_SETTINGS))
    );

    let unit = nodes[0]["formParams"]["unit_id"].to_string();
    let saved = save(
        &project,
        json!({
            "action": "upsert",
            "values": form_values("modbus_tcp", &[("address", "10.0.0.9:502"), ("unit_id", &unit)]),
            "connection": nodes[0]["id"],
            "project": nodes[0]["project"],
            "expected_params": nodes[0]["params"],
            "project_params": nodes[0]["projectParams"],
        }),
    );
    assert!(saved.applied, "{saved:?}");
    assert_eq!(couplers(&project), [("10.0.0.9:502".to_owned(), 5)]);
}

/// The project's MQTT connections, as the canvas draws them under the runtime `runtime` on `fleet`.
fn drawn_mqtt(fleet: &CanvasFleet, runtime: &str) -> Vec<Value> {
    named(fleet, runtime)
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.protocol == "mqtt")
        .map(|endpoint| serde_json::to_value(endpoint).expect("the connection's JSON"))
        .collect()
}

/// The text of each parameter that the form of `node` shows, as the inspector fills its fields with
/// them over the catalog's defaults ([`form_values`]).
fn shown_values(node: &Value) -> Vec<(String, String)> {
    node["formParams"]
        .as_object()
        .expect("the form's parameters")
        .iter()
        .map(|(field, value)| {
            let text = match value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            (field.clone(), text)
        })
        .collect()
}

#[test]
fn an_mqtt_connections_form_saved_as_it_was_shown_keeps_its_stored_password() {
    // Specification 25 §5.9 and specification 11, communication apply mutation (checklist G578).
    // The project's files hold an MQTT connection to 127.0.0.1:1883 as `plant` with the password
    // `s3cret`. Its form shows the password as `<redacted>` and never the stored one; the form,
    // saved with its reconnect time changed from 500 to 750 ms, keeps `s3cret` in `io.toml`, and
    // the answer gives the password as `<redacted>`. A wrong implementation writes `<redacted>` as
    // the password (until G578), so that the broker refuses the runtime's login, or shows the stored
    // password in the form or the answer.
    let project = project(
        "canvas-form-mqtt-password",
        "[[io.drivers]]\nname = \"mqtt\"\n\
         params = { broker = \"127.0.0.1:1883\", username = \"plant\", password = \"s3cret\", reconnect_ms = 500 }\n",
    );
    project.write(
        "runtime.toml",
        &runtime_toml("line", "unix:///tmp/trust-canvas-form-mqtt.sock", None),
    );
    let stopped = canvas(&project, None);
    let nodes = drawn_mqtt(&stopped, "line");
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    assert_eq!(nodes[0]["formParams"]["password"], json!("<redacted>"));
    assert!(
        !nodes[0].to_string().contains("s3cret"),
        "the canvas shows the password: {}",
        nodes[0]
    );

    let mut shown = shown_values(&nodes[0]);
    for (field, text) in &mut shown {
        if field == "reconnect_ms" {
            *text = "750".to_owned();
        }
    }
    let given: Vec<(&str, &str)> = shown
        .iter()
        .map(|(field, text)| (field.as_str(), text.as_str()))
        .collect();
    let saved = act_json(json!({
        "op": "comm_save",
        "project": project.path,
        "args": {
            "protocol": "mqtt",
            "schema": catalog(),
            "action": "upsert",
            "values": form_values("mqtt", &given),
            "connection": nodes[0]["id"],
            "project": true,
            "expected_params": nodes[0]["params"],
            "project_params": nodes[0]["projectParams"],
        },
    }));
    assert!(saved.applied, "{saved:?}");
    let io: toml::Table = std::fs::read_to_string(project.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is TOML");
    let params = &io["io"]["drivers"][0]["params"];
    assert_eq!(params["password"].as_str(), Some("s3cret"));
    assert_eq!(params["username"].as_str(), Some("plant"));
    assert_eq!(params["reconnect_ms"].as_integer(), Some(750));
    assert_eq!(result(&saved)["params"]["password"], json!("<redacted>"));
    let answer = serde_json::to_string(&saved).expect("the answer's JSON");
    assert!(
        !answer.contains("s3cret"),
        "the answer gives the password: {answer}"
    );
}
