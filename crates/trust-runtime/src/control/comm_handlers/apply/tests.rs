use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;

use super::*;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

fn project(label: &str) -> PathBuf {
    let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-comm-apply-instance-id-{}-{label}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create comm.apply project");
    root
}

fn request(value: serde_json::Value) -> CommApplyRequest {
    serde_json::from_value(value).expect("decode comm.apply request")
}

fn modbus_params(address: &str, unit_id: u64) -> serde_json::Value {
    json!({
        "address": address,
        "unit_id": unit_id,
        "input_start": 0,
        "output_start": 0,
        "timeout_ms": 500,
        "on_error": "warn",
    })
}

#[test]
fn save_returns_the_written_instance_id() {
    let root = project("written-id");
    fs::write(
        root.join("io.toml"),
        concat!(
            "[io]\n",
            "safe_state = [{ address = \"%QW2\", value = \"4242\" }]\n",
            "\n",
            "[[io.drivers]]\n",
            "name = \"modbus-tcp\"\n",
            "\n",
            "[io.drivers.params]\n",
            "address = \"127.0.0.1:1502\"\n",
            "unit_id = 2\n",
            "input_start = 5\n",
            "output_start = 7\n",
            "timeout_ms = 750\n",
            "on_error = \"warn\"\n",
        ),
    )
    .expect("write io.toml");

    // spec 11 §6.8.1a: adding a second Modbus TCP driver writes it at index 1.
    let added = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp",
            "action": "add",
            "params": modbus_params("127.0.0.1:1503", 3),
        })),
    );
    // A wrong implementation that echoed request.instance_id would answer None here.
    assert!(added.applied, "add must apply: {added:?}");
    assert_eq!(
        added.instance_id.as_deref(),
        Some("modbus_tcp:1"),
        "an add must answer the project-local id it wrote"
    );
    let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    let first = text.find("127.0.0.1:1502").expect("first driver address");
    let second = text.find("127.0.0.1:1503").expect("second driver address");
    assert!(
        first < second,
        "the added driver must be written at index 1: {text}"
    );

    // Editing the first driver keeps its index 0.
    let edited = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp",
            "action": "edit",
            "instance_id": "modbus_tcp:0",
            "params": modbus_params("127.0.0.1:1504", 2),
        })),
    );
    // A wrong implementation that reused index 1 or echoed the request id fails here.
    assert!(edited.applied, "edit must apply: {edited:?}");
    assert_eq!(
        edited.instance_id.as_deref(),
        Some("modbus_tcp:0"),
        "an edit must answer the project-local id it wrote"
    );
    let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    assert!(text.contains("127.0.0.1:1504"), "{text}");
    assert!(
        !text.contains("127.0.0.1:1502"),
        "the edited driver must be replaced: {text}"
    );

    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_modbus_driver_keeps_the_expected_identity_it_states_and_writes_no_blank_one() {
    // Specification 11, "Compare with the project" (the project's devices): a `modbus-tcp` driver states the
    // `vendor_name`, `product_code` and `revision` it expects, and a blank one states nothing. A wrong
    // implementation drops the stated keys (the Discover pane then compares against nothing), writes the blank
    // `revision = ""` into the file, or accepts a number where text is required.
    let root = project("expected-identity");
    let mut params = modbus_params("127.0.0.1:1502", 2);
    params["vendor_name"] = json!("Acme");
    params["product_code"] = json!("AC-100");
    params["revision"] = json!("  ");

    let applied = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({ "protocol": "modbus_tcp", "action": "add", "params": params })),
    );

    assert!(applied.applied, "the driver is written: {applied:?}");
    let written: toml::Table = fs::read_to_string(root.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is a TOML document");
    let driver = &written["io"]["drivers"][0]["params"];
    assert_eq!(driver["vendor_name"].as_str(), Some("Acme"));
    assert_eq!(driver["product_code"].as_str(), Some("AC-100"));
    assert!(
        driver.get("revision").is_none(),
        "a blank expected revision states nothing and is not written: {driver}"
    );

    let mut wrong = modbus_params("127.0.0.1:1502", 2);
    wrong["product_code"] = json!(7);
    let refused = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "modbus_tcp", "action": "edit", "instance_id": "modbus_tcp:0", "params": wrong
        })),
    );
    assert!(!refused.applied, "a number is not a product code");
    assert_eq!(
        refused
            .field_errors
            .iter()
            .map(|error| (error.field.as_str(), error.message.as_str()))
            .collect::<Vec<_>>(),
        vec![(
            "product_code",
            "product_code: must be text, the identity the device is expected to report"
        )]
    );
    fs::remove_dir_all(&root).ok();
}

/// The MQTT parameters that `io.toml` at `root` holds for its first driver.
fn first_driver_params(root: &std::path::Path) -> toml::Value {
    let written: toml::Table = fs::read_to_string(root.join("io.toml"))
        .expect("read io.toml")
        .parse()
        .expect("io.toml is a TOML document");
    written["io"]["drivers"][0]["params"].clone()
}

#[test]
fn an_mqtt_user_name_alone_is_written_with_its_empty_password() {
    // Specification 32 §3: a connection form's empty password field gives no password where no username is
    // given, and beside a username the empty password stays, so a broker that takes a username alone is
    // configured. A wrong implementation leaves the empty password out, and the driver's rules then refuse the
    // username without its password; or it writes the empty username and password of a form without a login.
    let root = project("mqtt-user-name-alone");
    let params = json!({ "broker": "127.0.0.1:1883", "username": "device-7", "password": "" });
    let alone = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({ "protocol": "mqtt", "action": "add", "params": params })),
    );
    assert!(alone.applied, "the driver is written: {alone:?}");
    let driver = first_driver_params(&root);
    assert_eq!(driver["username"].as_str(), Some("device-7"));
    assert_eq!(driver["password"].as_str(), Some(""));

    let params = json!({ "broker": "127.0.0.1:1883", "username": "", "password": "" });
    let no_login = apply_request_with_project_root(
        Some(root.as_path()),
        request(json!({
            "protocol": "mqtt", "action": "edit", "instance_id": "mqtt:0", "params": params
        })),
    );
    assert!(no_login.applied, "the driver is written: {no_login:?}");
    let driver = first_driver_params(&root);
    assert!(
        driver.get("username").is_none() && driver.get("password").is_none(),
        "a form without a login writes neither key: {driver}"
    );
    fs::remove_dir_all(&root).ok();
}
