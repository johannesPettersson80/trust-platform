//! The OPC UA server's form on the canvas keeps the login that the project's files save for the
//! server, which it never shows (specification 25 §5.9; specification 11, communication apply
//! mutation; checklist G570). Every expected value is written out from the project's files below.

use serde_json::{json, Value};

use super::plans_tests::{drawn, source_of};
use super::save_tests::{form_values, project};
use super::tests::{act_json, catalog, fleet_of};
use crate::test_project::runtime_toml;

/// An OPC UA server section that only its saved login may use, over an encrypted channel.
const SERVER_WITH_LOGIN: &str = "[runtime.opcua]\nenabled = true\n\
    listen = \"127.0.0.1:4840\"\nendpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\n\
    publish_interval_ms = 250\nmax_nodes = 128\nexpose = [\"Level\"]\n\
    security_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\n\
    allow_anonymous = false\nusername = \"operator\"\npassword = \"stored-secret\"\n";

/// The values that the inspector's form of `node` holds: for each field of the catalog's
/// `protocol`, the text of the value that the node's form parameters give (an empty text for a
/// null, compact JSON for a list), else the field's default (`valuesFor`, SchemaFields.tsx), with
/// `changed` typed over them.
fn shown_form(
    node: &Value,
    protocol: &str,
    changed: &[(&str, &str)],
) -> serde_json::Map<String, Value> {
    let schema = catalog();
    let fields: Vec<String> = schema["protocols"]
        .as_array()
        .and_then(|protocols| {
            protocols
                .iter()
                .find(|entry| entry["id"] == json!(protocol))
        })
        .and_then(|entry| entry["fields"].as_array())
        .expect("the catalog's fields")
        .iter()
        .map(|field| field["id"].as_str().expect("a field ID").to_owned())
        .collect();
    let mut given: Vec<(String, String)> = Vec::new();
    for field in &fields {
        let shown = match node["formParams"].get(field) {
            None => continue,
            Some(Value::Null) => String::new(),
            Some(Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
        };
        given.push((field.clone(), shown));
    }
    for (field, text) in changed {
        given.retain(|(name, _)| name != field);
        given.push(((*field).to_owned(), (*text).to_owned()));
    }
    let given: Vec<(&str, &str)> = given
        .iter()
        .map(|(field, text)| (field.as_str(), text.as_str()))
        .collect();
    form_values(protocol, &given)
}

#[test]
fn the_opcua_servers_form_saved_as_it_was_shown_keeps_the_saved_login() {
    // Specification 25 §5.9 and specification 11, communication apply mutation (checklist G570).
    // The project's files save the login `operator` / `stored-secret` for an OPC UA server without
    // anonymous access. The canvas shows the server without either value; its form, saved with the
    // publish interval changed from 250 to 500 ms, keeps both in `runtime.toml` and writes no
    // `remove_login`. A wrong implementation deletes the login, or refuses the Save with `Enable
    // anonymous access for testing or set username/password.` (until G570).
    let project = project(
        "canvas-opcua-login",
        "[[io.drivers]]\nname = \"loopback\"\n",
    );
    project.write(
        "runtime.toml",
        &format!(
            "{}\n{SERVER_WITH_LOGIN}",
            runtime_toml("line", "unix:///tmp/trust-canvas-opcua-login.sock", None)
        ),
    );
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let canvas = fleet_of(json!({ "project": configured, "run_mode": "online" }));
    let servers = drawn(&canvas, "line", "opcua");
    assert_eq!(servers.len(), 1, "{servers:?}");
    let drawn_server = servers[0].to_string();
    assert!(
        !drawn_server.contains("operator") && !drawn_server.contains("stored-secret"),
        "the canvas shows the saved login: {drawn_server}"
    );

    let mut args = source_of(&servers[0]);
    args["protocol"] = json!("opcua");
    args["schema"] = catalog();
    args["action"] = json!("upsert");
    args["values"] = Value::Object(shown_form(
        &servers[0],
        "opcua",
        &[("publish_interval_ms", "500")],
    ));
    let saved = act_json(json!({ "op": "comm_save", "project": project.path, "args": args }));
    assert!(saved.applied, "{saved:?}");

    let written: toml::Table = std::fs::read_to_string(project.join("runtime.toml"))
        .expect("read runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    let server = &written["runtime"]["opcua"];
    assert_eq!(server["username"].as_str(), Some("operator"));
    assert_eq!(server["password"].as_str(), Some("stored-secret"));
    assert_eq!(server["publish_interval_ms"].as_integer(), Some(500));
    assert_eq!(server["allow_anonymous"].as_bool(), Some(false));
    assert!(server.get("remove_login").is_none(), "{server}");
    assert!(
        !format!("{saved:?}").contains("stored-secret"),
        "the answer gives the password: {saved:?}"
    );
}
