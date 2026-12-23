//! What a chip keeps of its own, against scripted answers (specification 34 TARGET-02; specification
//! 11, the device settings contract). Every expected request and value is worked out from there.

use std::time::Duration;

use serde_json::{json, Value};

use crate::device::{network, read, store_and_restart, Network, Stored};
use crate::fake_runtime::{answering, FakeRuntime};
use crate::{ControlClient, ControlEndpoint};

fn ok(result: &Value) -> String {
    json!({ "id": 1, "ok": true, "result": result }).to_string()
}

fn refused(error: &str) -> String {
    json!({ "id": 1, "ok": false, "error": error }).to_string()
}

/// A chip that gives `answers` in turn, whatever number the request has.
fn chip(answers: Vec<String>) -> (FakeRuntime, ControlClient) {
    let numbered = answers
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            let mut line: Value = serde_json::from_str(&line).expect("an answer");
            line["id"] = json!(index + 1);
            line.to_string()
        })
        .collect();
    let chip = answering(numbered);
    let endpoint = ControlEndpoint::parse(&chip.endpoint).expect("an endpoint");
    let client =
        ControlClient::connect(&endpoint, None, Duration::from_secs(5)).expect("connected");
    (chip, client)
}

fn asked(chip: FakeRuntime, client: ControlClient) -> Vec<String> {
    drop(client);
    chip.requests()
        .iter()
        .map(|request| request["type"].as_str().expect("a type").to_owned())
        .collect()
}

/// A chip that has stored nothing reports `null`, which is no setting at all. Catches a `null` that
/// every reader after this one would have to know.
#[test]
fn a_chip_without_settings_has_an_empty_table() {
    let (_chip, mut client) = chip(vec![
        ok(&json!({ "state": "stopped", "runtime_id": "esp32c6-0a1b2c" })),
        ok(&json!({ "settings": null, "sequence": null })),
    ]);
    assert_eq!(
        read(&mut client).expect("read"),
        Stored {
            runtime_id: "esp32c6-0a1b2c".to_owned(),
            stopped: true,
            sequence: None,
            settings: json!({})
        }
    );
}

/// `device.set` needs a stopped program (specification 34 TARGET-02), and `shutdown` answers before
/// the program has stopped. Catches settings sent while the program still stops, which the chip
/// refuses, and a chip that is left without its restart.
#[test]
fn a_running_program_stops_before_the_settings_are_stored_and_starts_with_the_chip() {
    let (chip, mut client) = chip(vec![
        ok(&json!({ "state": "running" })),
        ok(&json!({ "status": "stopping" })),
        ok(&json!({ "state": "running" })),
        ok(&json!({ "state": "stopped" })),
        ok(&json!({ "status": "stored", "sequence": 3, "applies": "boot" })),
        ok(&json!({ "status": "resetting" })),
    ]);
    let settings = json!({ "device": { "name": "line-3" } });
    let stored = store_and_restart(&mut client, &settings).expect("stored");
    assert_eq!(stored, Some(3), "the number that the next read finds");
    drop(client);
    let requests = chip.requests();
    let kinds: Vec<&str> = requests
        .iter()
        .map(|request| request["type"].as_str().expect("a type"))
        .collect();
    assert_eq!(
        kinds,
        [
            "status",
            "shutdown",
            "status",
            "status",
            "device.set",
            "device.reset"
        ]
    );
    assert_eq!(requests[4]["params"]["settings"], settings);
}

/// Settings that the chip refuses change nothing, so a program that ran before runs after it.
/// Catches a machine that stands still because a name had a wrong letter.
#[test]
fn a_refusal_starts_the_program_again() {
    let (chip, mut client) = chip(vec![
        ok(&json!({ "state": "running" })),
        ok(&json!({ "status": "stopping" })),
        ok(&json!({ "state": "stopped" })),
        refused("network.ethernet: the ESP32-C6 has no Ethernet"),
        ok(&json!({ "status": "resetting" })),
    ]);
    let refusal = store_and_restart(&mut client, &json!({})).expect_err("refused");
    assert_eq!(
        refusal.to_string(),
        "network.ethernet: the ESP32-C6 has no Ethernet"
    );
    assert_eq!(
        asked(chip, client).last().map(String::as_str),
        Some("device.reset")
    );
}

/// A program that was stopped stays stopped when the chip refuses the settings: a restart would
/// start it, and nobody asked for that.
#[test]
fn a_refusal_leaves_a_stopped_program_stopped() {
    let (chip, mut client) = chip(vec![
        ok(&json!({ "state": "stopped" })),
        refused("control.port must be 1 to 65535"),
    ]);
    store_and_restart(&mut client, &json!({})).expect_err("refused");
    assert_eq!(asked(chip, client), ["status", "device.set"]);
}

/// The address comes with its prefix length (specification 11, `capabilities`), which no endpoint
/// takes; a chip without a network reports `null`.
#[test]
fn the_network_gives_an_address_that_an_endpoint_takes() {
    let (_chip, mut client) = chip(vec![
        ok(&json!({ "network": {
            "interface": "wifi", "link": "up", "address": "192.168.1.20/24", "control_port": 9901,
            "error": null
        } })),
        ok(&json!({ "network": {
            "interface": "wifi", "link": "down", "address": null, "control_port": null,
            "error": "joining the Wi-Fi network failed: wrong password"
        } })),
        ok(&json!({ "network": null })),
    ]);
    assert_eq!(
        network(&mut client).expect("answered"),
        Some(Network {
            address: Some("192.168.1.20".into()),
            control_port: Some(9901),
            error: None
        })
    );
    assert_eq!(
        network(&mut client).expect("answered"),
        Some(Network {
            address: None,
            control_port: None,
            error: Some("joining the Wi-Fi network failed: wrong password".into())
        })
    );
    assert_eq!(network(&mut client).expect("answered"), None);
}
