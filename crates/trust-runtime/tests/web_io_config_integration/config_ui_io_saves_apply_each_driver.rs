//! Specification 11, I/O configuration routes: a save through `POST /api/config-ui/io/config`
//! writes only drivers that the runtime accepts, each applied as a connection form applies it:
//! without its empty optional values, and checked by its own rules, the rest of the text and its
//! comments as they were. Until checklist G527 (8 December 2026) an MQTT driver's empty user name
//! and password were written, which the driver's rules refuse (specification 32 §3).

use super::config_ui_io_saves_name_the_revision::{read, save, serve_runtime_a};
use super::*;

/// The MQTT example (examples/communication/mqtt/io.toml) as Hardware saved it until checklist
/// G527, with a comment: its module's empty client identifier, user name and password beside the
/// example's parameters.
const HARDWARE_WROTE: &str = r#"# Line 2's supervisory broker.
[io]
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

/// The text that the save is expected to write for `HARDWARE_WROTE` with the topic `topic_in`:
/// the same text without the empty user name and password. The stored empty client identifier
/// stays: it asks the broker for one (specification 32 §3), and the form cannot show it apart from
/// an empty field.
fn without_empty_values(topic_in: &str) -> String {
    HARDWARE_WROTE
        .replace("username = \"\"\npassword = \"\"\n", "")
        .replace("trust/examples/mqtt/in\"", &format!("{topic_in}\""))
}

/// The file that Hardware wrote, saved with a changed topic as standalone Settings saves a text:
/// the redacted empty password stands for no credential, the empty user name and password are left
/// out, the stored empty client identifier stays, and the comment and every other line stay. Wrong
/// behaviour caught: the save refused as a changed authentication context (until G527), the empty
/// credentials written again, the broker's identifier turned into the runtime's own, and the
/// comment or another line lost.
#[test]
fn the_configuration_route_saves_hardwares_mqtt_file_without_its_empty_values() {
    let (base, project) = serve_runtime_a("config-ui-io-form-save", Some(HARDWARE_WROTE));
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    let text = read["text"].as_str().expect("the read's text");
    assert!(text.contains("password = \"<redacted>\""), "{text}");

    let edited = text.replace("trust/examples/mqtt/in\"", "trust/examples/mqtt/in-b\"");
    let (status, answer) = save(
        &base,
        json!({
            "runtime_id": "runtime-a",
            "text": edited,
            "expected_revision": read["revision"],
        }),
    );
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        without_empty_values("trust/examples/mqtt/in-b")
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A text whose MQTT keep-alive is above 65,535 s (specification 32 §2) is refused as invalid
/// (400) with the driver's refusal, and `io.toml` stays as it was. Wrong behaviour caught: a file
/// written that the runtime refuses at its next start.
#[test]
fn the_configuration_route_refuses_a_driver_that_a_rule_refuses() {
    let shipped = without_empty_values("trust/examples/mqtt/in");
    let (base, project) = serve_runtime_a("config-ui-io-form-refused", Some(&shipped));
    let (_, read) = read(&base);
    let text = read["text"].as_str().expect("the read's text");
    let edited = text.replace("keep_alive_s = 5", "keep_alive_s = 65536");
    let (status, answer) = save(
        &base,
        json!({
            "runtime_id": "runtime-a",
            "text": edited,
            "expected_revision": read["revision"],
        }),
    );
    assert_eq!(status, 400, "{answer}");
    let message = answer["message"].as_str().unwrap_or_default();
    assert!(message.contains("mqtt: keep_alive_s:"), "{answer}");
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        shipped
    );
    let _ = std::fs::remove_dir_all(project);
}
