//! `comm.apply` owns no safe state: an `io.toml` keeps its `safe_state` entries exactly as they
//! are stored, and one without any, or one that a request creates, gets none (specification 11,
//! communication apply mutation; checklist G579).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;

use super::*;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// An empty project folder of its own.
fn project(label: &str) -> PathBuf {
    let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
    let root = trust_test_support::unique_temp_path(&format!(
        "trust-comm-apply-safe-state-{}-{label}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("create comm.apply project");
    root
}

/// `comm.apply` of `request` on the project at `root`.
fn apply(root: &Path, request: serde_json::Value) -> CommApplyResponse {
    apply_request_with_project_root(
        Some(root),
        serde_json::from_value(request).expect("decode comm.apply request"),
    )
}

/// The parameters of a Modbus TCP device at `address`.
fn modbus(address: &str) -> serde_json::Value {
    json!({
        "address": address,
        "unit_id": 2,
        "input_start": 0,
        "output_start": 0,
        "timeout_ms": 500,
        "on_error": "warn",
    })
}

/// An edit of the first Modbus TCP connection that moves it to 127.0.0.1:1503.
fn edit_to_1503() -> serde_json::Value {
    json!({
        "protocol": "modbus_tcp",
        "action": "edit",
        "instance_id": "modbus_tcp:0",
        "params": modbus("127.0.0.1:1503"),
    })
}

/// One Modbus TCP connection at 127.0.0.1:1502, and nothing else.
const ONE_DRIVER: &str = concat!(
    "[[io.drivers]]\n",
    "name = \"modbus-tcp\"\n",
    "params = { address = \"127.0.0.1:1502\", unit_id = 2, input_start = 0, output_start = 0, ",
    "timeout_ms = 500, on_error = \"warn\" }\n",
);

#[test]
fn an_io_toml_without_a_safe_state_gets_none() {
    // Specification 11 (communication apply mutation): no action owns the safe state, so an
    // `io.toml` without one, or one that a request creates, gets none, since a stop or a fault
    // without a configured safe state writes nothing (section 6.6). None of the projects below
    // holds a safe state: an edit of the one connection of an `io.toml`, an add to an `io.toml`
    // without `[io]`, and an add to a project without an `io.toml` each write the connection at
    // 127.0.0.1:1503 and no `safe_state`. A wrong implementation adds `%QX0.0 = FALSE`, which every
    // stop and fault then writes to an output that nobody gave a safe value (checklist G579).
    let add = json!({
        "protocol": "modbus_tcp",
        "action": "add",
        "params": modbus("127.0.0.1:1503"),
    });
    let cases = [
        ("edit", Some(ONE_DRIVER), edit_to_1503()),
        ("no-io-table", Some("# The project's I/O.\n"), add.clone()),
        ("no-file", None, add),
    ];
    for (label, stored, request) in cases {
        let root = project(label);
        if let Some(stored) = stored {
            fs::write(root.join("io.toml"), stored).expect("write io.toml");
        }

        let answer = apply(&root, request);

        assert!(answer.applied, "{label}: {answer:?}");
        let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
        assert!(text.contains("127.0.0.1:1503"), "{label}: {text}");
        assert!(!text.contains("safe_state"), "{label}: {text}");
        fs::remove_dir_all(&root).ok();
    }
}

#[test]
fn an_io_toml_keeps_its_safe_state_exactly_as_stored() {
    // Specification 11 (communication apply mutation): an `io.toml` keeps its `safe_state` entries
    // exactly as they are stored, comments among them. An edit of the project's one connection
    // writes its new address, 127.0.0.1:1503, and leaves the two entries below as the text holds
    // them: their `[[io.safe_state]]` form, their values and both comments. A wrong implementation
    // writes the entries again in a form of its own, such as an inline array without the comments,
    // or adds or drops an entry.
    const SAFE_STATE: &str = concat!(
        "# The brake stays applied while the runtime is stopped.\n",
        "[[io.safe_state]]\n",
        "address = \"%QX0.1\"\n",
        "value = \"TRUE\" # applied\n",
        "\n",
        "[[io.safe_state]]\n",
        "address = \"%QW2\"\n",
        "value = \"0\"\n",
    );
    let root = project("kept");
    fs::write(root.join("io.toml"), format!("{ONE_DRIVER}\n{SAFE_STATE}")).expect("write io.toml");

    let answer = apply(&root, edit_to_1503());

    assert!(answer.applied, "{answer:?}");
    let text = fs::read_to_string(root.join("io.toml")).expect("read io.toml");
    assert!(text.contains("127.0.0.1:1503"), "{text}");
    assert!(text.contains(SAFE_STATE), "{text}");
    assert_eq!(text.matches("safe_state").count(), 2, "{text}");
    fs::remove_dir_all(&root).ok();
}
