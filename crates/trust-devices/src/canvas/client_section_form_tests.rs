//! Each client's form on the canvas shows the client's section of `runtime.toml` as the project
//! stores it, and the OPC UA client's form saves it as it shows it (specification 25 §5.9;
//! specification 11, fleet endpoint parameters; checklist G586). Every expected value is written
//! out from the project's files below.

use serde_json::{json, Value};

use super::plans_tests::{drawn, source_of};
use super::save_tests::{project, shown_form};
use super::tests::{act_json, catalog, fleet_of};
use crate::test_project::runtime_toml;

/// The OPC UA client's section: its connections in `configs/client.toml`, polled every 500 ms.
const OPCUA_SECTION: &str = "enabled = true\nconfig_path = \"configs/client.toml\"\n\
    poll_interval_ms = 500\n";

/// The OPC UA client's file: `plant-a` reads a level without a login.
const OPCUA_FILE: &str = "[[connections]]\nname = \"plant-a\"\n\
    endpoint_url = \"opc.tcp://10.0.0.5:4840\"\nsecurity_policy = \"none\"\n\
    security_mode = \"none\"\nauth = \"anonymous\"\ntrust_server_certificate = false\n\
    poll_interval_ms = 250\ntimeout_ms = 1000\n\n\
    [[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\n\
    access = \"read\"\n";

/// The ADS client's section: its connections in `configs/plc.toml`, serviced every 50 ms.
const ADS_SECTION: &str = "enabled = true\nconfig_path = \"configs/plc.toml\"\n\
    worker_tick_interval_ms = 50\n";

/// The ADS client's file: `line-b` reads and writes a speed by its symbol.
const ADS_FILE: &str = "[[connections]]\nname = \"line-b\"\n\
    target_net_id = \"5.23.91.13.1.1\"\nhost = \"192.0.2.11\"\nams_port = 852\n\
    auto_add_route = true\n\n\
    [[connections.points]]\nsymbol = \"MAIN.Speed\"\nvar = \"line_b_speed\"\ntype = \"REAL\"\n\
    access = \"read_write\"\n";

/// A project of the runtime `line` whose `runtime.toml` holds `section` as `[runtime.{name}]`.
fn project_with(label: &str, name: &str, section: &str) -> crate::test_project::TempFolder {
    let project = project(label, "[[io.drivers]]\nname = \"loopback\"\n");
    let socket = format!("unix:///tmp/trust-{label}.sock");
    project.write(
        "runtime.toml",
        &format!(
            "{}\n[runtime.{name}]\n{section}",
            runtime_toml("line", &socket, None)
        ),
    );
    project
}

/// The one drawn connection of `protocol` in the project's topology.
fn drawn_one(project: &crate::test_project::TempFolder, protocol: &str) -> Value {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let canvas = fleet_of(json!({ "project": configured, "run_mode": "online" }));
    let mut nodes = drawn(&canvas, "line", protocol);
    assert_eq!(nodes.len(), 1, "{nodes:?}");
    nodes.remove(0)
}

#[test]
fn the_opcua_clients_form_saved_as_it_was_shown_keeps_its_file_and_poll_interval() {
    // Specification 25 §5.9 and specification 11, fleet endpoint parameters (checklist G586). The
    // project keeps the OPC UA client's connections in `configs/client.toml` and polls them every
    // 500 ms. The client's form shows both; saved as it was shown, it writes `plant-a` back to
    // `configs/client.toml` as the file holds it and leaves the section as it was, and no
    // `opcua_client.toml` appears. A wrong implementation shows the section's defaults,
    // `opcua_client.toml` and 250 ms, and its Save writes `plant-a` to `opcua_client.toml`, points
    // `runtime.toml` there and polls every 250 ms (until G586).
    let project = project_with("canvas-opcua-client-section", "opcua_client", OPCUA_SECTION);
    project.write("configs/client.toml", OPCUA_FILE);
    let client = drawn_one(&project, "opcua_client");

    let shown = shown_form(&client, "opcua_client", &[]);
    assert_eq!(
        [
            &shown["enabled"],
            &shown["config_path"],
            &shown["poll_interval_ms"]
        ],
        [&json!("true"), &json!("configs/client.toml"), &json!("500")]
    );
    let mut args = source_of(&client);
    args["protocol"] = json!("opcua_client");
    args["schema"] = catalog();
    args["action"] = json!("upsert");
    args["values"] = Value::Object(shown);
    let saved = act_json(json!({ "op": "comm_save", "project": project.path, "args": args }));
    assert!(saved.applied, "{saved:?}");

    let written: toml::Table = std::fs::read_to_string(project.join("configs/client.toml"))
        .expect("read the client file")
        .parse()
        .expect("the client file is TOML");
    let expected: toml::Table = OPCUA_FILE.parse().expect("the stored client file");
    assert_eq!(written, expected);
    let runtime: toml::Table = std::fs::read_to_string(project.join("runtime.toml"))
        .expect("read runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    let section: toml::Table = OPCUA_SECTION.parse().expect("the stored section");
    assert_eq!(
        runtime["runtime"]["opcua_client"],
        toml::Value::Table(section)
    );
    assert!(
        !project.join("opcua_client.toml").exists(),
        "the Save wrote the default client file"
    );
}

#[test]
fn the_ads_clients_form_shows_its_file_and_update_interval() {
    // Specification 25 §5.9 and specification 11, fleet endpoint parameters (checklist G586). The
    // project keeps the ADS client's connections in `configs/plc.toml` and services them every
    // 50 ms. The client's form shows both, as it shows the connection `line-b`. A wrong
    // implementation shows the section's defaults, `ads.toml` and 20 ms, which a Save writes
    // (until G586).
    let project = project_with("canvas-ads-client-section", "ads", ADS_SECTION);
    project.write("configs/plc.toml", ADS_FILE);
    let client = drawn_one(&project, "ads");

    let shown = shown_form(&client, "ads", &[]);
    assert_eq!(
        [
            &shown["enabled"],
            &shown["config_path"],
            &shown["worker_tick_interval_ms"]
        ],
        [&json!("true"), &json!("configs/plc.toml"), &json!("50")]
    );
    let connections: Value = serde_json::from_str(
        shown["connections"]
            .as_str()
            .expect("the connections as the form shows them"),
    )
    .expect("the connections are JSON");
    assert_eq!(connections[0]["name"], json!("line-b"));
}
