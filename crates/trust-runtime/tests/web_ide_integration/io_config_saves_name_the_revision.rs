//! Specification 11, I/O configuration routes: a save through `POST /api/ide/io/config` names the
//! revision of `io.toml` that its caller read, the configuration revision of the stored text, and
//! writes only while the stored text still has that revision. A revision is keyed with the
//! runtime's own key, so these tests take revisions from the runtime's answers. Until checklist G519 (8 December
//! 2026) the route took no revision: where Settings could not read the configuration, as when the
//! runtime was busy, it saved a default with the one value changed, and the other drivers and the
//! safe state were gone.

use super::*;
use sha2::{Digest, Sha256};

/// The I/O configuration of the multi-driver example (examples/communication/multi_driver/io.toml):
/// a Modbus/TCP drive, an MQTT broker and the drive's safe state.
const STORED: &str = r#"# The drive: a Modbus/TCP device whose discrete input 0 says the drive is ready and whose coil 0
# runs it.
[[io.drivers]]
name = "modbus-tcp"

[io.drivers.params]
address = "127.0.0.1:1502"
unit_id = 1
timeout_ms = 500
on_error = "fault"

[[io.drivers.params.input_points]]
image_offset = 0
image_bit = 0
address = 0
function = "read_discrete_inputs"
data_type = "bool"

[[io.drivers.params.output_points]]
image_offset = 0
image_bit = 0
address = 0
function = "write_single_coil"
data_type = "bool"

# The supervisory system: an MQTT broker.
[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
reconnect_ms = 500
keep_alive_s = 5
on_error = "warn"
mappings = [
  { tag = "P1.RemoteStart", topic = "trust/examples/multi/start", direction = "read" },
  { tag = "P1.Run", topic = "trust/examples/multi/running", direction = "write" },
]

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// The plain SHA-256 of `text` in lowercase hexadecimal, which no revision is (checklist G526).
fn plain_sha256(text: &[u8]) -> String {
    Sha256::digest(text)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A Web IDE served from `project`, and an editor session of it.
pub(super) fn editor(project: &std::path::Path) -> (String, String) {
    let state = control_state(source_fixture(), ControlMode::Debug, None);
    let base = start_test_server(state, project.to_path_buf(), WebAuthMode::Local);
    let (status, session) = request_json(
        "POST",
        &format!("{base}/api/ide/session"),
        Some(json!({ "role": "editor" })),
        &[],
    );
    assert_eq!(status, 200, "{session}");
    let token = session["result"]["token"]
        .as_str()
        .expect("session token")
        .to_string();
    (base, token)
}

pub(super) fn read_io_config(base: &str, session: &str) -> (u16, Value) {
    request_json(
        "GET",
        &format!("{base}/api/ide/io/config"),
        None,
        &[("X-Trust-Ide-Session", session)],
    )
}

/// The revision that a read gives.
fn read_revision(base: &str, session: &str) -> String {
    let (status, read) = read_io_config(base, session);
    assert_eq!(status, 200, "{read}");
    read["result"]["revision"]
        .as_str()
        .expect("a revision")
        .to_string()
}

pub(super) fn save_io_config(base: &str, session: &str, body: Value) -> (u16, Value) {
    request_json(
        "POST",
        &format!("{base}/api/ide/io/config"),
        Some(body),
        &[("X-Trust-Ide-Session", session)],
    )
}

/// What a read gave, with the MQTT broker's address changed, as Settings saves one value: the drivers,
/// the safe state and the revision that the read gave.
fn with_broker(read: &Value, broker: &str) -> Value {
    let config = &read["result"];
    let mut drivers = config["drivers"].clone();
    for driver in drivers.as_array_mut().expect("drivers") {
        if driver["name"] == json!("mqtt") {
            driver["params"]["broker"] = json!(broker);
        }
    }
    json!({
        "drivers": drivers,
        "safe_state": config["safe_state"],
        "use_system_io": false,
        "expected_revision": config["revision"],
    })
}

/// The names of the drivers and the safe-state addresses of the `io.toml` text `text`.
fn drivers_and_safe_state(text: &str) -> (Vec<String>, Vec<String>) {
    let parsed: toml::Value = toml::from_str(text).expect("io.toml is TOML");
    let io = &parsed["io"];
    let names = io["drivers"]
        .as_array()
        .expect("io.drivers")
        .iter()
        .map(|driver| driver["name"].as_str().expect("driver name").to_string())
        .collect();
    let addresses = io["safe_state"]
        .as_array()
        .expect("io.safe_state")
        .iter()
        .map(|entry| entry["address"].as_str().expect("address").to_string())
        .collect();
    (names, addresses)
}

/// A read gives the revision of the stored text: the same while the text stays, another once any
/// byte of it changes, a comment's too, and the empty text's where the project has no `io.toml`.
/// No revision is the text's plain SHA-256, with which a client that has the redacted text could
/// test guesses of a redacted secret. Wrong behaviour caught: a read without a revision, one with
/// the revision of the configuration as rendered instead of the stored text, which no save could
/// name and which a comment leaves as it was, and the plain SHA-256 (G526).
#[test]
fn a_read_gives_the_revision_of_the_stored_text() {
    let project = make_project("io-revision-read");
    let (base, session) = editor(&project);
    let empty = read_revision(&base, &session);
    assert_ne!(empty, plain_sha256(b""));
    std::fs::write(project.join("io.toml"), STORED).expect("write io.toml");
    let stored = read_revision(&base, &session);
    assert_ne!(stored, empty);
    assert_ne!(stored, plain_sha256(STORED.as_bytes()));
    assert_eq!(read_revision(&base, &session), stored, "the text stays");
    std::fs::write(project.join("io.toml"), format!("{STORED}# A comment.\n"))
        .expect("write io.toml");
    assert_ne!(read_revision(&base, &session), stored, "a comment changed");
    std::fs::remove_file(project.join("io.toml")).expect("remove io.toml");
    assert_eq!(read_revision(&base, &session), empty);
    let _ = std::fs::remove_dir_all(project);
}

/// A save that names no revision is refused with 400 and `io.toml` stays as it is, whether the
/// request leaves the revision out or sends null, an empty or a blank one. Wrong behaviour caught
/// (G519): a client that could not read the configuration saves a default with one value over the
/// drivers and the safe state.
#[test]
fn a_save_that_names_no_revision_is_refused_and_writes_nothing() {
    let project = make_project("io-revision-missing");
    std::fs::write(project.join("io.toml"), STORED).expect("write io.toml");
    let (base, session) = editor(&project);
    let default_with_one_value = json!({
        "drivers": [{ "name": "mqtt", "params": { "broker": "127.0.0.1:1889" } }],
        "safe_state": [],
        "use_system_io": false,
    });
    for revision in [None, Some(Value::Null), Some(json!("")), Some(json!("  "))] {
        let mut body = default_with_one_value.clone();
        if let Some(revision) = revision.clone() {
            body["expected_revision"] = revision;
        }
        let (status, answer) = save_io_config(&base, &session, body);
        assert_eq!(status, 400, "revision {revision:?}: {answer}");
        assert_eq!(
            std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
            STORED,
            "revision {revision:?}"
        );
    }
    let _ = std::fs::remove_dir_all(project);
}

/// A save at a revision that the stored text no longer has is a conflict (409) that names the
/// current revision, and what the other writer wrote stays. Wrong behaviour caught: a save that
/// writes over a change made after its read.
#[test]
fn a_save_at_a_stale_revision_is_a_conflict_that_names_the_current_one() {
    let project = make_project("io-revision-stale");
    std::fs::write(project.join("io.toml"), STORED).expect("write io.toml");
    let (base, session) = editor(&project);
    let (_, read) = read_io_config(&base, &session);
    let changed = STORED.replace("on_error = \"warn\"", "on_error = \"fault\"");
    std::fs::write(project.join("io.toml"), &changed).expect("another writer");
    let (status, answer) = save_io_config(&base, &session, with_broker(&read, "127.0.0.1:1889"));
    assert_eq!(status, 409, "{answer}");
    assert_ne!(answer["current_revision"], read["result"]["revision"]);
    assert_eq!(
        answer["current_revision"],
        json!(read_revision(&base, &session))
    );
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        changed
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A save at the stored text's revision writes the configuration with the drivers and the safe state
/// that it did not change, and gives the revision of the text it wrote: a read gives the same, and a
/// save at the revision read before is a conflict now. Wrong behaviour caught: a save that gives no
/// revision or the old one, so that the next save is a conflict with its own write; a revision that
/// stays valid after the text changed.
#[test]
fn a_save_at_the_current_revision_writes_and_gives_the_new_revision() {
    let project = make_project("io-revision-current");
    std::fs::write(project.join("io.toml"), STORED).expect("write io.toml");
    let (base, session) = editor(&project);
    let (_, read) = read_io_config(&base, &session);
    let (status, answer) = save_io_config(&base, &session, with_broker(&read, "127.0.0.1:1889"));
    assert_eq!(status, 200, "{answer}");
    let written = std::fs::read(project.join("io.toml")).expect("read io.toml");
    let text = String::from_utf8(written.clone()).expect("UTF-8");
    assert!(text.contains("broker = \"127.0.0.1:1889\""), "{text}");
    assert_eq!(
        drivers_and_safe_state(&text),
        (
            vec!["modbus-tcp".to_string(), "mqtt".to_string()],
            vec!["%QX0.0".to_string()]
        )
    );
    assert_ne!(answer["result"]["revision"], read["result"]["revision"]);
    let (_, reread) = read_io_config(&base, &session);
    assert_eq!(reread["result"]["revision"], answer["result"]["revision"]);
    let (status, stale) = save_io_config(&base, &session, with_broker(&read, "127.0.0.1:1890"));
    assert_eq!(status, 409, "{stale}");
    assert_eq!(
        std::fs::read(project.join("io.toml")).expect("read io.toml"),
        written
    );
    let _ = std::fs::remove_dir_all(project);
}

/// Where the project has no `io.toml`, a save at the empty text's revision creates it and one at
/// another revision is a conflict that creates nothing; a save that takes the system configuration
/// removes the file and gives the empty text's revision. Wrong behaviour caught: a create refused, a
/// save at any revision accepted where there is no file, and a removal that gives the revision of
/// a text that is no longer there.
#[test]
fn a_project_without_io_toml_is_saved_at_the_empty_texts_revision() {
    let project = make_project("io-revision-create");
    let (base, session) = editor(&project);
    let config = json!({
        "drivers": [{ "name": "mqtt", "params": { "broker": "127.0.0.1:1883", "topic_in": "in", "topic_out": "out" } }],
        "safe_state": [{ "address": "%QX0.0", "value": "FALSE" }],
        "use_system_io": false,
    });
    let empty = read_revision(&base, &session);
    let mut stale = config.clone();
    stale["expected_revision"] = json!("0".repeat(64));
    let (status, answer) = save_io_config(&base, &session, stale);
    assert_eq!(status, 409, "{answer}");
    assert_eq!(answer["current_revision"], json!(empty));
    assert!(!project.join("io.toml").exists());

    let mut create = config.clone();
    create["expected_revision"] = json!(empty);
    let (status, created) = save_io_config(&base, &session, create);
    assert_eq!(status, 200, "{created}");
    assert!(project.join("io.toml").exists(), "io.toml created");
    assert_ne!(created["result"]["revision"], json!(empty));
    assert_eq!(
        created["result"]["revision"],
        json!(read_revision(&base, &session))
    );

    let (status, removed) = save_io_config(
        &base,
        &session,
        json!({ "use_system_io": true, "expected_revision": created["result"]["revision"] }),
    );
    assert_eq!(status, 200, "{removed}");
    assert!(!project.join("io.toml").exists());
    assert_eq!(removed["result"]["revision"], json!(empty));
    let _ = std::fs::remove_dir_all(project);
}

/// An `io.toml` that is there but cannot be read, here one that is not UTF-8, has no revision: a
/// save at the empty text's revision is refused and the file stays. Wrong behaviour caught: a file
/// that cannot be read counted as empty, so that a save writes over it.
#[test]
fn a_save_never_replaces_an_io_toml_that_cannot_be_read() {
    let project = make_project("io-revision-unreadable");
    let (base, session) = editor(&project);
    let empty = read_revision(&base, &session);
    let unreadable: &[u8] = b"[io]\ndriver = \"simulated\"\n# \xff\xfe not UTF-8\n";
    std::fs::write(project.join("io.toml"), unreadable).expect("write io.toml");
    let (status, answer) = save_io_config(
        &base,
        &session,
        json!({
            "drivers": [{ "name": "simulated", "params": {} }],
            "safe_state": [],
            "use_system_io": false,
            "expected_revision": empty,
        }),
    );
    assert_eq!(status, 400, "{answer}");
    assert_eq!(
        std::fs::read(project.join("io.toml")).expect("read io.toml"),
        unreadable
    );
    let _ = std::fs::remove_dir_all(project);
}
