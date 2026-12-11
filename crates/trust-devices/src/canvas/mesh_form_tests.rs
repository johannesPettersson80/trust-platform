//! The mesh's form on the canvas saves the mesh as it shows it (specification 25 §5.9;
//! specification 11, "Service clients", fleet endpoint parameters; checklist G583). Every expected
//! value is written out from the project's files below.

use serde_json::json;

use super::plans_tests::{drawn, source_of};
use super::save_tests::{project, shown_form};
use super::tests::{act_json, catalog, fleet_of};
use crate::test_project::runtime_toml;

/// A mesh section that maps one remote topic to a local variable, publishes one topic and pins the
/// version of one plugin.
const MESH: &str = "[runtime.mesh]\nenabled = true\nrole = \"peer\"\nlisten = \"0.0.0.0:5200\"\n\
    connect = [\"10.0.0.20:7447\"]\ntls = false\npublish = [\"plant/level\"]\n\
    subscribe = { \"plant/setpoint\" = \"Main.Setpoint\" }\nzenohd_version = \"1.7.2\"\n\
    plugin_versions = { \"zenoh-plugin-mqtt\" = \"1.7.2\" }\n";

#[test]
fn the_meshs_form_saved_as_it_was_shown_keeps_its_subscriptions_and_plugin_versions() {
    // Specification 25 §5.9 and specification 11, "Service clients" (checklist G583). The
    // project's files map the remote topic `plant/setpoint` to `Main.Setpoint` and pin
    // `zenoh-plugin-mqtt` at 1.7.2. The mesh's form, filled from its drawn node and saved with a
    // second published topic, writes the second topic and keeps the mapping and the pin as tables.
    // A wrong implementation refuses the Save with `Enter a JSON object.` for `subscribe` and
    // `plugin_versions`, because the topology gave them as lists (until G583).
    let project = project("canvas-mesh-form", "[[io.drivers]]\nname = \"loopback\"\n");
    project.write(
        "runtime.toml",
        &format!(
            "{}\n{MESH}",
            runtime_toml("line", "unix:///tmp/trust-canvas-mesh-form.sock", None)
        ),
    );
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let canvas = fleet_of(json!({ "project": configured, "run_mode": "online" }));
    let meshes = drawn(&canvas, "line", "mesh");
    assert_eq!(meshes.len(), 1, "{meshes:?}");

    let mut args = source_of(&meshes[0]);
    args["protocol"] = json!("mesh");
    args["schema"] = catalog();
    args["action"] = json!("upsert");
    args["values"] = serde_json::Value::Object(shown_form(
        &meshes[0],
        "mesh",
        &[("publish", "[\"plant/level\",\"plant/flow\"]")],
    ));
    let saved = act_json(json!({ "op": "comm_save", "project": project.path, "args": args }));
    assert!(saved.applied, "{saved:?}");

    let written: toml::Table = std::fs::read_to_string(project.join("runtime.toml"))
        .expect("read runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    let mesh = &written["runtime"]["mesh"];
    let expected: toml::Table = toml::from_str(
        "subscribe = { \"plant/setpoint\" = \"Main.Setpoint\" }\n\
         plugin_versions = { \"zenoh-plugin-mqtt\" = \"1.7.2\" }\n\
         publish = [\"plant/level\", \"plant/flow\"]\n\
         connect = [\"10.0.0.20:7447\"]\n",
    )
    .expect("the expected values");
    for (key, value) in &expected {
        assert_eq!(mesh.get(key), Some(value), "{key} in {mesh}");
    }
}
