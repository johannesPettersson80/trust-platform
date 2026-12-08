//! Specification 11, I/O configuration routes: a save through `POST /api/ide/io/config` writes only
//! drivers that the runtime accepts, each applied as a connection form applies it: without its
//! empty optional values, and checked by its own rules. Until checklist G527 (8 December 2026)
//! Hardware wrote an MQTT driver's empty user name and password, which the driver's rules refuse
//! (specification 32 §3): `trust-runtime validate` refused the project, and every later save that
//! kept the redacted password was refused as a changed authentication context.

use super::io_config_saves_name_the_revision::{editor, read_io_config, save_io_config};
use super::*;

/// The MQTT example (examples/communication/mqtt/io.toml) as Hardware saved it until checklist
/// G527: its module's empty client identifier, user name and password beside the example's
/// parameters.
const HARDWARE_WROTE: &str = r#"[io]
driver = "mqtt"

[io.params]
broker = "127.0.0.1:1883"
client_id = ""
username = ""
password = ""
topic_in = "trust/examples/mqtt/in"
topic_out = "trust/examples/mqtt/out"
reconnect_ms = 500
keep_alive_s = 5
allow_insecure_remote = false
on_error = "warn"

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// The MQTT driver's parameters of the `io.toml` at `path`.
fn mqtt_params(path: &std::path::Path) -> toml::Value {
    trust_runtime::config::IoConfig::load(path)
        .expect("io.toml")
        .drivers
        .into_iter()
        .find(|driver| driver.name == "mqtt")
        .expect("the MQTT driver")
        .params
}

/// Whether the runtime accepts each enabled driver of the `io.toml` at `path`, as `trust-runtime
/// validate` and the runtime's start check them; the refusal otherwise.
fn runtime_accepts(path: &std::path::Path) -> Result<(), String> {
    let config = trust_runtime::config::IoConfig::load(path).map_err(|error| error.to_string())?;
    let registry = trust_runtime::io::IoDriverRegistry::default_registry();
    config
        .drivers
        .iter()
        .filter(|driver| driver.enabled)
        .try_for_each(|driver| {
            registry
                .validate(driver.name.as_str(), &driver.params)
                .map_err(|error| error.to_string())
        })
}

/// What a read gave, with the MQTT driver's `key` set to `value`, as Settings and Hardware save a
/// change: the drivers, the safe state and the revision that the read gave.
fn with_mqtt(read: &Value, key: &str, value: Value) -> Value {
    let config = &read["result"];
    let mut drivers = config["drivers"].clone();
    for driver in drivers.as_array_mut().expect("drivers") {
        if driver["name"] == json!("mqtt") {
            driver["params"][key] = value.clone();
        }
    }
    json!({
        "drivers": drivers,
        "safe_state": config["safe_state"],
        "use_system_io": false,
        "expected_revision": config["revision"],
    })
}

/// The file that Hardware wrote is saved with a changed topic, as Settings saves one: the save
/// keeps the redacted empty password, which stands for no credential, leaves out the empty user
/// name and password, keeps the stored empty client identifier, which asks the broker for one
/// (specification 32 §3) and which the form cannot show apart from an empty field, and writes a
/// file that the runtime accepts. Wrong behaviour caught: the save refused as a changed
/// authentication context (until G527), the empty credentials written again, the broker's
/// identifier turned into the runtime's own, and a file that the runtime refuses.
#[test]
fn hardwares_mqtt_file_is_saved_without_its_empty_values_and_the_runtime_accepts_it() {
    let project = make_project("io-form-save-hardware-mqtt");
    let path = project.join("io.toml");
    std::fs::write(&path, HARDWARE_WROTE).expect("write io.toml");
    let refused = runtime_accepts(&path).expect_err("the runtime refuses Hardware's file");
    assert!(refused.contains("mqtt: username:"), "{refused}");
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");
    assert_eq!(
        read["result"]["drivers"][0]["params"]["password"],
        json!("<redacted>")
    );

    let body = with_mqtt(&read, "topic_in", json!("trust/examples/mqtt/in-b"));
    let (status, answer) = save_io_config(&base, &session, body);
    assert_eq!(status, 200, "{answer}");
    let params = mqtt_params(&path);
    for key in ["username", "password"] {
        assert!(params.get(key).is_none(), "{key} is left out: {params}");
    }
    assert_eq!(
        params.get("client_id").and_then(toml::Value::as_str),
        Some("")
    );
    assert_eq!(
        params.get("topic_in").and_then(toml::Value::as_str),
        Some("trust/examples/mqtt/in-b")
    );
    assert_eq!(runtime_accepts(&path), Ok(()));
    let _ = std::fs::remove_dir_all(project);
}

/// An MQTT driver with a user name and password and no client identifier, as the example ships
/// with credentials added. Hardware saves a changed topic with the client identifier empty, as its
/// defaults give it, and the redacted password: the save keeps the stored password, writes no
/// client identifier, and the runtime accepts the file. Wrong behaviour caught: the empty field
/// compared as a changed client identifier, so the save was refused as a changed authentication
/// context (the review of checklist G527), and the empty identifier written, which would have
/// turned the runtime's own identifier into the broker's.
#[test]
fn hardwares_empty_client_id_keeps_the_stored_credentials() {
    let project = make_project("io-form-save-credentials-no-client-id");
    let path = project.join("io.toml");
    let stored = HARDWARE_WROTE
        .replace("client_id = \"\"\n", "")
        .replace("username = \"\"", "username = \"plant\"")
        .replace("password = \"\"", "password = \"secret-7\"");
    std::fs::write(&path, &stored).expect("write io.toml");
    assert_eq!(runtime_accepts(&path), Ok(()));
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");
    assert!(read["result"]["drivers"][0]["params"]
        .get("client_id")
        .is_none());

    let mut body = with_mqtt(&read, "topic_in", json!("trust/examples/mqtt/in-b"));
    body["drivers"][0]["params"]["client_id"] = json!("");
    let (status, answer) = save_io_config(&base, &session, body);
    assert_eq!(status, 200, "{answer}");
    let params = mqtt_params(&path);
    assert!(params.get("client_id").is_none(), "{params}");
    assert_eq!(
        params.get("password").and_then(toml::Value::as_str),
        Some("secret-7")
    );
    assert_eq!(
        params.get("topic_in").and_then(toml::Value::as_str),
        Some("trust/examples/mqtt/in-b")
    );
    assert_eq!(runtime_accepts(&path), Ok(()));
    let _ = std::fs::remove_dir_all(project);
}

/// A broker that takes a user name alone: the stored user name beside an empty password, which
/// every read gives as the marker. A save with a changed topic keeps the empty password beside the
/// user name, and the runtime accepts the file. Wrong behaviour caught: the empty password left
/// out as a form's empty field, which leaves the user name without its password, a pair that the
/// driver's rules refuse (specification 32 §3), so the save was refused.
#[test]
fn a_user_name_alone_keeps_its_empty_password() {
    let project = make_project("io-form-save-user-name-alone");
    let path = project.join("io.toml");
    let stored = HARDWARE_WROTE
        .replace("client_id = \"\"\n", "")
        .replace("username = \"\"", "username = \"device-7\"");
    std::fs::write(&path, &stored).expect("write io.toml");
    assert_eq!(runtime_accepts(&path), Ok(()));
    let (base, session) = editor(&project);
    let (status, read) = read_io_config(&base, &session);
    assert_eq!(status, 200, "{read}");
    assert_eq!(
        read["result"]["drivers"][0]["params"]["password"],
        json!("<redacted>")
    );

    let body = with_mqtt(&read, "topic_in", json!("trust/examples/mqtt/in-b"));
    let (status, answer) = save_io_config(&base, &session, body);
    assert_eq!(status, 200, "{answer}");
    let params = mqtt_params(&path);
    assert_eq!(
        params.get("username").and_then(toml::Value::as_str),
        Some("device-7")
    );
    assert_eq!(
        params.get("password").and_then(toml::Value::as_str),
        Some("")
    );
    assert_eq!(runtime_accepts(&path), Ok(()));
    let _ = std::fs::remove_dir_all(project);
}

/// A save whose MQTT keep-alive is above 65,535 s (specification 32 §2) is refused as invalid with
/// the driver's refusal, and `io.toml` stays as it was. Wrong behaviour caught: a file written
/// that the runtime refuses at its next start.
#[test]
fn a_save_whose_driver_a_rule_refuses_is_refused_and_writes_nothing() {
    let project = make_project("io-form-save-refused");
    let path = project.join("io.toml");
    let shipped =
        HARDWARE_WROTE.replace("client_id = \"\"\nusername = \"\"\npassword = \"\"\n", "");
    std::fs::write(&path, &shipped).expect("write io.toml");
    assert_eq!(runtime_accepts(&path), Ok(()));
    let (base, session) = editor(&project);
    let (_, read) = read_io_config(&base, &session);

    let (status, answer) = save_io_config(
        &base,
        &session,
        with_mqtt(&read, "keep_alive_s", json!(65_536)),
    );
    assert_eq!(status, 400, "{answer}");
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.contains("mqtt: keep_alive_s:"), "{answer}");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read io.toml"),
        shipped
    );
    let _ = std::fs::remove_dir_all(project);
}
