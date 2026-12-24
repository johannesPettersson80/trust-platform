//! A saved MQTT connection may name certificate files that only the runtime's computer has
//! (specification 32 §3).

use serde_json::json;

use super::{apply_request_with_project_root, first_driver_params, project, request};

/// Catches a save that is refused because this computer lacks a file of the runtime's computer, and
/// one that writes another path than the one that was typed.
#[test]
fn a_broker_may_name_a_certificate_of_the_runtimes_computer() {
    let root = project("broker-certificate");
    for path in [
        "/etc/trust/certs/not-on-this-computer.pem",
        "certs/not-here-yet.pem",
    ] {
        let saved = apply_request_with_project_root(
            Some(root.as_path()),
            request(json!({
                "protocol": "mqtt", "action": "upsert", "params": {
                    "broker": "mqtts://broker.example.test:8883", "tls": true, "tls_ca_path": path
                }
            })),
        );
        assert!(saved.applied, "{path}: {saved:?}");
        assert_eq!(
            first_driver_params(&root)["tls_ca_path"].as_str(),
            Some(path)
        );
    }
}
