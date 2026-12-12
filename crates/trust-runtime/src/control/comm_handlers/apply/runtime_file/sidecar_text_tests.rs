//! Devices & Connections' Apply of ADS and OPC UA client connections edits the stored sidecar in
//! place (specification 11, communication apply mutation and security), through `comm.apply`'s
//! in-process entry, on projects whose files are written out below with comments. Each expected
//! file is the stored one with the change worked out by hand.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
use crate::control::comm_handlers::apply::apply_project_value;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// An OPC UA client file with a line for the file, a comment above its connection and its point,
/// and a comment after a value.
const OPCUA_CLIENT: &str = r#"## opcua_client.toml: the servers that this runtime reads and writes.

# The line's server
[[connections]]
name = "line1"
endpoint_url = "opc.tcp://127.0.0.1:4840/trust"
security_policy = "none"
security_mode = "none"
auth = "anonymous"
trust_server_certificate = false
poll_interval_ms = 100 # ten polls a second

# The conveyor's speed
[[connections.points]]
var = "conveyor_speed"
node_id = "ns=2;s=MAIN.conveyor_speed"
type = "REAL"
access = "read"
"#;

/// An ADS file with a line for the file and a comment above its connection and its point.
const ADS: &str = r#"## ads.toml: the TwinCAT runtimes that this runtime reads and writes.

# The line's PLC
[[connections]]
name = "line1"
target_net_id = "5.23.91.12.1.1"
host = "192.168.10.5"
ams_port = 851
transport = "plain"
insecure_transport = true

# The line's temperature
[[connections.points]]
symbol = "MAIN.Temperature"
var = "line1_temp"
type = "REAL"
"#;

/// A project folder whose `runtime.toml` is the product's template with the client `section`
/// (`opcua_client` or `ads`) enabled and pointing at `file`, which holds `stored`; removed when
/// dropped.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(label: &str, section: &str, file: &str, stored: &str) -> Self {
        let mut doc: toml_edit::DocumentMut =
            render_runtime_toml(&SmolStr::new("sidecar-runtime"), 10)
                .parse()
                .expect("the template is TOML");
        doc["runtime"][section]["enabled"] = toml_edit::value(true);
        doc["runtime"][section]["config_path"] = toml_edit::value(file);
        let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-sidecar-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project");
        fs::write(root.join("runtime.toml"), doc.to_string()).expect("write runtime.toml");
        fs::write(root.join(file), stored).expect("write the sidecar");
        Self { root }
    }

    /// The text of the project's file `path`.
    fn file(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).expect("read the sidecar")
    }

    /// `comm.apply` of `protocol` with `action` and the form's values `form`.
    fn apply(&self, protocol: &str, action: &str, form: Value) -> Value {
        apply_project_value(
            &self.root,
            json!({ "protocol": protocol, "action": action, "params": form, "dry_run": false }),
        )
        .expect("comm.apply answers")
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// An Edit that changes a connection's polling interval writes that value in place. Catches the
/// Apply writing the file again from the form's values, which drops the file's line and every
/// comment, as it did before G587 C2b, and a replaced value that loses the comment after it.
#[test]
fn an_opcua_client_edit_sets_the_changed_value_in_place() {
    let project = Project::new(
        "opcua-edit",
        "opcua_client",
        "opcua_client.toml",
        OPCUA_CLIENT,
    );
    let answer = project.apply(
        "opcua_client",
        "edit",
        json!({
            "enabled": true,
            "config_path": "opcua_client.toml",
            "connections": [{
                "name": "line1",
                "endpoint_url": "opc.tcp://127.0.0.1:4840/trust",
                "security_policy": "none",
                "security_mode": "none",
                "auth": "anonymous",
                "trust_server_certificate": false,
                "poll_interval_ms": 250,
                "points": [{
                    "var": "conveyor_speed",
                    "node_id": "ns=2;s=MAIN.conveyor_speed",
                    "type": "REAL",
                    "access": "read",
                }],
            }],
        }),
    );
    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.file("opcua_client.toml"),
        OPCUA_CLIENT.replace(
            "poll_interval_ms = 100 # ten polls a second",
            "poll_interval_ms = 250 # ten polls a second"
        )
    );
}

/// An Add of a connection writes it after the stored one, with its point under a header of its
/// own, and leaves the stored connection and the comments as they are written. Catches the Apply
/// writing the whole file again, and a new connection written inline.
#[test]
fn an_ads_add_writes_the_new_connection_after_the_stored_one() {
    let project = Project::new("ads-add", "ads", "ads.toml", ADS);
    let answer = project.apply(
        "ads",
        "add",
        json!({
            "enabled": true,
            "config_path": "ads.toml",
            "worker_tick_interval_ms": 20,
            "connections": [{
                "name": "line2",
                "target_net_id": "5.23.91.12.1.2",
                "host": "192.168.10.6",
                "ams_port": 851,
                "transport": "plain",
                "insecure_transport": true,
                "points": [{
                    "symbol": "MAIN.Pressure",
                    "var": "line2_pressure",
                    "type": "REAL",
                }],
            }],
        }),
    );
    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.file("ads.toml"),
        format!(
            "{ADS}\n[[connections]]\nams_port = 851\nhost = \"192.168.10.6\"\n\
             insecure_transport = true\nname = \"line2\"\ntarget_net_id = \"5.23.91.12.1.2\"\n\
             transport = \"plain\"\n\n[[connections.points]]\nsymbol = \"MAIN.Pressure\"\n\
             type = \"REAL\"\nvar = \"line2_pressure\"\n"
        )
    );
}

/// An Add of a device that the stored connection reads, the same net ID, host and port (851 where
/// the Add leaves it out), writes nothing of it, whatever its name, as Devices & Connections' Add
/// device sends it, without points (specification 11, communication apply mutation and security).
/// Catches an Add that writes the device a second time under its new name, which the ADS file
/// refuses for its missing point, so that the Add of a stored device would fail.
#[test]
fn an_ads_add_of_a_stored_target_writes_nothing_of_it() {
    let project = Project::new("ads-add-stored", "ads", "ads.toml", ADS);
    let answer = project.apply(
        "ads",
        "add",
        json!({
            "enabled": true,
            "config_path": "ads.toml",
            "worker_tick_interval_ms": 20,
            "connections": [{
                "name": "line1-again",
                "target_net_id": "5.23.91.12.1.1",
                "host": "192.168.10.5",
                "local_net_id": "192.168.10.2.1.1",
                "transport": "plain",
                "insecure_transport": true,
                "auto_add_route": false,
                "points": [],
            }],
        }),
    );
    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(project.file("ads.toml"), ADS);
}
