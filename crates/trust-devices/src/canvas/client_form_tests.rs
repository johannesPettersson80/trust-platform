//! The OPC UA client's form on the canvas saves the client as it shows it and keeps each
//! connection's saved login, which it never shows (specification 25 §5.9; specification 11,
//! communication apply mutation; checklist G584 and G570). Every expected value is written out
//! from the project's files below.

use serde_json::{json, Value};

use super::plans_tests::{drawn, source_of};
use super::save_tests::{project, shown_form};
use super::tests::{act_json, catalog, fleet_of};
use crate::test_project::runtime_toml;

/// The OPC UA client's section of `runtime.toml`: enabled, its connections in `opcua_client.toml`.
const CLIENT_SECTION: &str = "[runtime.opcua_client]\nenabled = true\n\
    config_path = \"opcua_client.toml\"\npoll_interval_ms = 250\n";

/// The client file: `plant-a`, which signs in as `operator`, reads a level.
const CLIENT_FILE: &str = "[[connections]]\nname = \"plant-a\"\n\
    endpoint_url = \"opc.tcp://10.0.0.5:4840\"\nsecurity_policy = \"basic256sha256\"\n\
    security_mode = \"sign_and_encrypt\"\nauth = \"username\"\nusername = \"operator\"\n\
    password = \"stored-secret\"\ntrust_server_certificate = false\npoll_interval_ms = 250\n\
    timeout_ms = 1000\n\n\
    [[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\n\
    access = \"read\"\n";

#[test]
fn the_opcua_clients_form_saved_as_it_was_shown_keeps_each_saved_login() {
    // Specification 25 §5.9 and specification 11, communication apply mutation (checklist G584
    // and G570). The project's files save the login `operator` / `stored-secret` for the OPC UA
    // client's connection `plant-a`. The canvas shows the client without either value; its form,
    // saved with the poll interval changed from 250 to 500 ms, writes `plant-a` as the client file
    // holds it, with the login and without the topology's `username_set` and `writable`. A wrong
    // implementation refuses the Save with ``unknown field `username_set` `` (until G584), or with
    // `OPC UA connection 'plant-a' username is required` (until G570).
    let project = project(
        "canvas-opcua-client",
        "[[io.drivers]]\nname = \"loopback\"\n",
    );
    project.write(
        "runtime.toml",
        &format!(
            "{}\n{CLIENT_SECTION}",
            runtime_toml("line", "unix:///tmp/trust-canvas-opcua-client.sock", None)
        ),
    );
    project.write("opcua_client.toml", CLIENT_FILE);
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let canvas = fleet_of(json!({ "project": configured, "run_mode": "online" }));
    let clients = drawn(&canvas, "line", "opcua_client");
    assert_eq!(clients.len(), 1, "{clients:?}");
    let drawn_client = clients[0].to_string();
    assert!(
        !drawn_client.contains("operator") && !drawn_client.contains("stored-secret"),
        "the canvas shows the saved login: {drawn_client}"
    );

    let mut args = source_of(&clients[0]);
    args["protocol"] = json!("opcua_client");
    args["schema"] = catalog();
    args["action"] = json!("upsert");
    args["values"] = Value::Object(shown_form(
        &clients[0],
        "opcua_client",
        &[("poll_interval_ms", "500")],
    ));
    let saved = act_json(json!({ "op": "comm_save", "project": project.path, "args": args }));
    assert!(saved.applied, "{saved:?}");

    let written: toml::Table = std::fs::read_to_string(project.join("opcua_client.toml"))
        .expect("read the client file")
        .parse()
        .expect("the client file is TOML");
    let expected: toml::Table = CLIENT_FILE.parse().expect("the stored client file");
    assert_eq!(written, expected);
    let runtime: toml::Table = std::fs::read_to_string(project.join("runtime.toml"))
        .expect("read runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    assert_eq!(
        runtime["runtime"]["opcua_client"]["poll_interval_ms"].as_integer(),
        Some(500)
    );
    assert!(
        !format!("{saved:?}").contains("stored-secret"),
        "the answer gives the password: {saved:?}"
    );
}
