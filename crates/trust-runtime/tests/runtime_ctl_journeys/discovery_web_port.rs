//! Runtime discovery's announcement (specification 11, runtime discovery), as a runtime finds its
//! own announcement and lists it at `/api/discovery`. Linux only: the runtime hears its own
//! announcement through the multicast that the machine's network interface sends back, as the
//! Linux runners of CI do.

use super::*;

/// A resource name of 60 bytes: `truST-` before it makes 66, more than the 63 that a DNS label holds.
const LONG_NAME: &str = "Bottling_Line_7_Filler_Main_Conveyor_Drive_Station_Unit_0042";

/// The example `memory_marker_counter`, with discovery on and advertising and its web interface on,
/// after the edit `name` of its `runtime.toml`, when one is given.
fn announcing(name: Option<(&'static str, &'static str)>) -> Runtime {
    let mut example = ExampleRuntime::new("memory_marker_counter").edit_source(
        "runtime.toml",
        "[runtime.discovery]\nenabled = false\nservice_name = \"truST\"\nadvertise = false",
        "[runtime.discovery]\nenabled = true\nservice_name = \"truST\"\nadvertise = true",
    );
    if let Some((from, to)) = name {
        example = example.edit_source("runtime.toml", from, to);
    }
    example.keep_discovery().web().start()
}

/// The item of `/api/discovery` that lists `runtime` by its own ID, once the runtime has found its
/// own announcement.
fn own_announcement(runtime: &Runtime) -> serde_json::Value {
    let served = runtime.web_base();
    let id = std::fs::read_to_string(runtime.project().join(".trust-runtime/runtime_id"))
        .expect("the runtime's ID")
        .trim()
        .to_string();
    let own_entry = || -> Option<serde_json::Value> {
        let body = ureq::get(&format!("{served}/api/discovery"))
            .call()
            .ok()?
            .body_mut()
            .read_to_string()
            .ok()?;
        let listed: serde_json::Value = serde_json::from_str(&body).ok()?;
        listed["items"]
            .as_array()?
            .iter()
            .find(|item| item["id"] == id.as_str())
            .cloned()
    };
    runtime.wait_until(
        CLIMB,
        "the runtime's own announcement at /api/discovery",
        || own_entry().is_some(),
    );
    own_entry().expect("the runtime's own announcement")
}

/// Specification 11, runtime discovery: the announcement names the web port that the web interface
/// serves, so a `listen` on port 0 announces the port that the system chose. A runtime whose web
/// interface listens on `127.0.0.1:0`, with discovery on and advertising, finds its own
/// announcement, and `/api/discovery` lists it, by the runtime's ID, with the port of the URL that
/// the runtime serves and `config.get` names as `web.url`. Wrong behaviour caught: port 0, the
/// configured one, which no client can reach, as when discovery started before the web server
/// (checklist G501).
#[test]
fn discovery_announces_the_port_that_the_web_interface_serves() {
    let runtime = announcing(None);
    let served = runtime.web_base();
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(config["web.url"], served.as_str(), "{config}");
    let port: u64 = served
        .rsplit(':')
        .next()
        .and_then(|port| port.parse().ok())
        .expect("the served URL's port");
    assert_ne!(port, 0, "the system chose a port: {served}");

    let entry = own_announcement(&runtime);
    assert_eq!(entry["web_port"], port, "{entry}");
    assert_eq!(entry["name"], "MarkerRes", "{entry}");
}

/// Specification 11, runtime discovery: the instance name `<service_name>-<runtime name>` is
/// shortened to 58 bytes, and the TXT record's `name` keeps the whole runtime name. A runtime whose
/// resource name has 60 bytes finds its own announcement, and `/api/discovery` lists it with its
/// whole name. Wrong behaviour caught: the 66-byte instance name sent as it is, which mDNS cannot
/// send, so that the runtime was never announced and nothing said why (checklist G716).
#[test]
fn a_runtime_whose_name_is_longer_than_a_dns_label_is_announced() {
    let runtime = announcing(Some((
        "name = \"MarkerRes\"",
        "name = \"Bottling_Line_7_Filler_Main_Conveyor_Drive_Station_Unit_0042\"",
    )));
    let entry = own_announcement(&runtime);
    assert_eq!(entry["name"], LONG_NAME, "{entry}");
}
