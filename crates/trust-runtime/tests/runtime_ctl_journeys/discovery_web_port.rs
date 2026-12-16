//! Runtime discovery's announcement of the web interface (specification 11, runtime discovery), as a
//! runtime finds its own announcement and lists it at `/api/discovery`.

use super::*;

/// Specification 11, runtime discovery: the announcement names the web port that the web interface
/// serves, so a `listen` on port 0 announces the port that the system chose. A runtime whose web
/// interface listens on `127.0.0.1:0`, with discovery on and advertising, finds its own
/// announcement, and `/api/discovery` lists it, by the runtime's ID, with the port of the URL that
/// the runtime serves and `config.get` names as `web.url`. Wrong behaviour caught: port 0, the
/// configured one, which no client can reach, as when discovery started before the web server
/// (checklist G501). Linux only: the runtime hears its own announcement through the multicast that
/// the machine's network interface sends back, as the Linux runners of CI do.
#[test]
fn discovery_announces_the_port_that_the_web_interface_serves() {
    let runtime = ExampleRuntime::new("memory_marker_counter")
        .edit_source(
            "runtime.toml",
            "[runtime.discovery]\nenabled = false\nservice_name = \"truST\"\nadvertise = false",
            "[runtime.discovery]\nenabled = true\nservice_name = \"truST\"\nadvertise = true",
        )
        .keep_discovery()
        .web()
        .start();
    let served = runtime.web_base();
    let config = runtime.ctl_result(&["config-get"]);
    assert_eq!(config["web.url"], served.as_str(), "{config}");
    let port: u64 = served
        .rsplit(':')
        .next()
        .and_then(|port| port.parse().ok())
        .expect("the served URL's port");
    assert_ne!(port, 0, "the system chose a port: {served}");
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
    let entry = own_entry().expect("the runtime's own announcement");
    assert_eq!(entry["web_port"], port, "{entry}");
    assert_eq!(entry["name"], "MarkerRes", "{entry}");
}
