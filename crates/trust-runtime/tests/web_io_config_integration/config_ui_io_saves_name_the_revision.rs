//! Specification 11, I/O configuration routes: `POST /api/config-ui/io/config` requires the revision
//! of `io.toml` that its caller read, the configuration revision of the stored text, and writes only
//! while the stored text still has it. Until checklist G519 (8 December 2026) a save
//! that named no revision was written whatever the file held.

use super::*;
use sha2::{Digest, Sha256};

/// A runtime's I/O configuration: an MQTT broker and the safe state of its output.
const STORED: &str = r#"# Line 2's supervisory broker.
[[io.drivers]]
name = "mqtt"

[io.drivers.params]
broker = "127.0.0.1:1883"
topic_in = "line2/in"
topic_out = "line2/out"

[[io.safe_state]]
address = "%QX0.0"
value = "FALSE"
"#;

/// The text that a client sends in place of the stored one.
const REPLACEMENT: &str = "[io]\ndriver = \"simulated\"\nparams = {}\n";

/// The revision that specification 11 defines for `text`, as this process's web interface gives
/// it: keyed with the key of this run, which the test's server shares, so that the routes are held
/// to the revision of the exact text that they read or wrote. The revision itself is proven by
/// `web::setup_support::revision_tests`.
pub(super) fn revision_of(text: &str) -> String {
    trust_runtime::web::configuration_revision(text)
}

/// The revision of the empty text, which a runtime without `io.toml` has.
pub(super) fn empty_text_revision() -> String {
    revision_of("")
}

/// The plain SHA-256 of `text` in lowercase hexadecimal, which no revision is (checklist G526).
fn plain_sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A standalone IDE over a project of one runtime, `runtime-a`, whose `io.toml` is `io` (none where
/// `io` is `None`), and the project's folder.
pub(super) fn serve_runtime_a(name: &str, io: Option<&str>) -> (String, std::path::PathBuf) {
    let project = make_project(name);
    std::fs::write(
        project.join("runtime.toml"),
        super::web_io_config_integration_part_21::runtime_toml("runtime-a", "test", ""),
    )
    .expect("write runtime.toml");
    if let Some(io) = io {
        std::fs::write(project.join("io.toml"), io).expect("write io.toml");
    }
    let base = start_test_server_config_ui(
        control_state_named(source_fixture(), "runtime-a"),
        project.clone(),
    );
    (base, project)
}

/// The status and JSON answer of a read of runtime-a's `io.toml` through the configuration route.
pub(super) fn read(base: &str) -> (u16, Value) {
    let mut response = ureq::get(&format!(
        "{base}/api/config-ui/io/config?runtime_id=runtime-a"
    ))
    .config()
    .http_status_as_error(false)
    .build()
    .call()
    .expect("read io.toml");
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().expect("answer");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// The status and JSON answer of a save of `body` through the configuration route.
pub(super) fn save(base: &str, body: Value) -> (u16, Value) {
    let mut response = ureq::post(&format!("{base}/api/config-ui/io/config"))
        .config()
        .http_status_as_error(false)
        .build()
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .expect("save io.toml");
    let status = response.status().as_u16();
    let text = response.body_mut().read_to_string().expect("answer");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// A save that names no revision is refused with 400 on `expected_revision` and `io.toml` stays,
/// whether the request leaves the revision out or sends null, an empty or a blank one; a save at
/// the revision that a read gave is written and gives the revision of the text it wrote. Wrong
/// behaviour caught (G519): a client that could not read the configuration saves its own text over
/// the drivers and the safe state.
#[test]
fn the_configuration_routes_io_save_needs_the_revision_it_read() {
    let (base, project) = serve_runtime_a("config-ui-io-revision", Some(STORED));

    for revision in [None, Some(Value::Null), Some(json!("")), Some(json!(" "))] {
        let mut body = json!({ "runtime_id": "runtime-a", "text": REPLACEMENT });
        if let Some(revision) = revision.clone() {
            body["expected_revision"] = revision;
        }
        let (status, answer) = save(&base, body);
        assert_eq!(status, 400, "revision {revision:?}: {answer}");
        assert_eq!(
            answer["field_errors"][0]["path"],
            json!("expected_revision"),
            "{answer}"
        );
        assert_eq!(
            std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
            STORED,
            "revision {revision:?}"
        );
    }

    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["revision"], json!(revision_of(STORED)));
    assert_ne!(read["revision"], json!(plain_sha256(STORED)));
    let (status, saved) = save(
        &base,
        json!({ "runtime_id": "runtime-a", "text": REPLACEMENT, "expected_revision": read["revision"] }),
    );
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["revision"], json!(revision_of(REPLACEMENT)));
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        REPLACEMENT
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A save at a revision other than the stored text's is refused as a conflict (409) that names the
/// current revision, and `io.toml` keeps the other writer's text. Wrong behaviour caught: a save
/// over a configuration changed since its caller read it is written, and the other writer's change
/// is lost.
#[test]
fn a_save_at_a_stale_revision_is_a_conflict_that_names_the_current_one() {
    let (base, project) = serve_runtime_a("config-ui-io-stale", Some(STORED));
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["revision"], json!(revision_of(STORED)));
    // Another writer changes the MQTT topic after the read.
    let changed = STORED.replace("line2/in", "line2/in-b");
    std::fs::write(project.join("io.toml"), &changed).expect("write io.toml");

    let (status, answer) = save(
        &base,
        json!({ "runtime_id": "runtime-a", "text": REPLACEMENT, "expected_revision": read["revision"] }),
    );
    assert_eq!(status, 409, "{answer}");
    assert_eq!(answer["error_code"], json!("conflict"), "{answer}");
    assert_eq!(
        answer["conflict_version"],
        json!(revision_of(&changed)),
        "{answer}"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        changed
    );
    let _ = std::fs::remove_dir_all(project);
}

/// A runtime without `io.toml` reads as the empty text, at the empty text's revision, and a save at
/// that revision writes the file. Wrong behaviour caught: no revision, or another one, for a
/// runtime that has no file, so that its first save is refused or names nothing.
#[test]
fn a_runtime_without_io_toml_is_saved_at_the_empty_texts_revision() {
    let (base, project) = serve_runtime_a("config-ui-io-absent", None);
    let (status, read) = read(&base);
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["text"], json!(""));
    assert_eq!(read["revision"], json!(empty_text_revision()));
    assert_ne!(read["revision"], json!(plain_sha256("")));

    let (status, saved) = save(
        &base,
        json!({ "runtime_id": "runtime-a", "text": REPLACEMENT, "expected_revision": empty_text_revision() }),
    );
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["revision"], json!(revision_of(REPLACEMENT)));
    assert_eq!(
        std::fs::read_to_string(project.join("io.toml")).expect("read io.toml"),
        REPLACEMENT
    );
    let _ = std::fs::remove_dir_all(project);
}

/// An `io.toml` that is there but cannot be read, here a folder, has no revision: the read is
/// refused, and a save at the empty text's revision is refused and leaves it. Wrong behaviour
/// caught (G519 review): the read gave the empty text's revision for it, as for a runtime without
/// the file.
#[test]
fn an_io_toml_that_cannot_be_read_has_no_revision_and_is_never_replaced() {
    let (base, project) = serve_runtime_a("config-ui-io-unreadable", None);
    std::fs::create_dir(project.join("io.toml")).expect("make io.toml a folder");

    let (status, read) = read(&base);
    assert_eq!(status, 400, "{read}");
    assert_eq!(read["error_code"], json!("io_read_failed"), "{read}");
    assert!(read.get("revision").is_none(), "{read}");

    let (status, answer) = save(
        &base,
        json!({ "runtime_id": "runtime-a", "text": REPLACEMENT, "expected_revision": empty_text_revision() }),
    );
    assert_eq!(status, 400, "{answer}");
    assert_eq!(answer["error_code"], json!("io_write_failed"), "{answer}");
    assert!(project.join("io.toml").is_dir());
    let _ = std::fs::remove_dir_all(project);
}
