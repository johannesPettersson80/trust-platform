//! `comm.apply` `expose` through the in-process entry that Devices & Connections writes a
//! project's files with (specification 11, "Communication apply mutation and security";
//! checklist G567). Every expected value is the stored file with only the named globals added.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use crate::control::comm_handlers::apply::apply_project_value;

static NEXT_PROJECT_ID: AtomicU64 = AtomicU64::new(0);

/// A complete runtime.toml that the configuration loader accepts, without a server of globals.
const BASE: &str = r#"[bundle]
version = 1

[resource]
name = "expose-runtime"
cycle_interval_ms = 100

[runtime]
execution_backend = "vm"

[runtime.control]
endpoint = "tcp://127.0.0.1:9900"
mode = "production"
debug_enabled = false
auth_token = "expose-contract-test-token"

[runtime.log]
level = "info"

[runtime.retain]
mode = "none"
save_interval_ms = 1000

[runtime.watchdog]
enabled = false
timeout_ms = 5000
action = "halt"

[runtime.fault]
policy = "halt"
"#;

/// An OPC UA server that allows anonymous access and stores the login of an HMI panel.
const ANONYMOUS_SERVER_WITH_LOGIN: &str = r#"
[runtime.opcua]
enabled = true
listen = "0.0.0.0:4840"
endpoint_path = "/"
namespace_uri = "urn:trust:runtime"
publish_interval_ms = 250
max_nodes = 128
# The HMI panel's login.
username = "operator"
password = "stored-secret"
allow_anonymous = true
expose = ["Main.Level"]
security_policy = "none"
security_mode = "none"
"#;

/// An OPC UA server that only its stored login may use.
const AUTHENTICATED_SERVER: &str = r#"
[runtime.opcua]
enabled = true
listen = "0.0.0.0:4840"
endpoint_path = "/"
namespace_uri = "urn:trust:runtime"
publish_interval_ms = 250
max_nodes = 128
username = "operator"
password = "stored-secret"
allow_anonymous = false
expose = []
security_policy = "basic256sha256"
security_mode = "sign_and_encrypt"
"#;

/// A disabled OPC UA server that exposes nothing yet, which the offline topology does not list.
const DISABLED_SERVER: &str = r#"
[runtime.opcua]
enabled = false
listen = "0.0.0.0:4841"
endpoint_path = "/plant"
namespace_uri = "urn:trust:runtime"
publish_interval_ms = 500
max_nodes = 64
expose = []
security_policy = "basic256sha256"
security_mode = "sign_and_encrypt"
allow_anonymous = true
"#;

/// An ADS server with one exposed global, no writable one, and one client route.
const ADS_SERVER: &str = r#"
[runtime.ads_server]
enabled = true
listen = "127.0.0.1"
ams_net_id = "127.0.0.1.1.1"
ads_port = 851
insecure_transport = true
writes_enabled = true
symbol_namespace = ""
expose = ["global.TankLevel"]
writable = []

[[runtime.ads_server.clients]]
ams_net_id = "127.0.0.1.1.100"
source_ip = "127.0.0.1"
"#;

/// A project folder whose runtime.toml holds [`BASE`] and `servers`; removed when dropped.
struct Project {
    root: PathBuf,
}

impl Project {
    fn new(label: &str, servers: &str) -> Self {
        let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-expose-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project");
        fs::write(root.join("runtime.toml"), format!("{BASE}{servers}"))
            .expect("write runtime.toml");
        Self { root }
    }

    fn runtime_toml(&self) -> String {
        fs::read_to_string(self.root.join("runtime.toml")).expect("read runtime.toml")
    }

    fn parsed(&self) -> toml::Table {
        toml::from_str(&self.runtime_toml()).expect("runtime.toml parses")
    }

    fn expose(&self, protocol: &str, params: Value) -> Value {
        apply(&self.root, protocol, params)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn apply(root: &Path, protocol: &str, params: Value) -> Value {
    apply_project_value(
        root,
        json!({ "protocol": protocol, "action": "expose", "params": params }),
    )
    .expect("comm.apply answers")
}

/// `table` with `[runtime.<section>] <list>` set to `names`.
fn with_list(mut table: toml::Table, section: &str, list: &str, names: &[&str]) -> toml::Table {
    let names = names
        .iter()
        .map(|name| toml::Value::String((*name).to_owned()))
        .collect();
    table["runtime"][section]
        .as_table_mut()
        .expect("the server's section")
        .insert(list.to_owned(), toml::Value::Array(names));
    table
}

/// The field errors of `answer`, each as its field and message.
fn refusals(answer: &Value) -> Vec<(String, String)> {
    answer["field_errors"]
        .as_array()
        .map(|errors| {
            errors
                .iter()
                .map(|error| {
                    (
                        error["field"].as_str().unwrap_or_default().to_owned(),
                        error["message"].as_str().unwrap_or_default().to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn refusal(field: &str, message: &str) -> (String, String) {
    (field.to_owned(), message.to_owned())
}

#[test]
fn an_anonymous_servers_stored_login_stays_when_globals_are_exposed() {
    // Specification 11: an `expose` appends each name that the list does not hold yet and keeps
    // every other stored key, the server's login among them. The server allows anonymous access
    // and stores an HMI panel's login. A wrong implementation writes the section from the
    // request, as an upsert does, which deletes the stored login (G567), or lists `Main.Level`
    // twice.
    let project = Project::new("anonymous", ANONYMOUS_SERVER_WITH_LOGIN);
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level", "Main.Pump"] }));

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(answer["action"], json!("expose"));
    assert_eq!(
        project.parsed(),
        with_list(before, "opcua", "expose", &["Main.Level", "Main.Pump"])
    );
    assert!(
        project.runtime_toml().contains("# The HMI panel's login."),
        "the section's comment stays"
    );
}

#[test]
fn an_authenticated_server_exposes_globals_with_its_stored_login() {
    // Specification 11: the runtime checks the section as it stands with the names added. Only
    // the stored login may use this server. A wrong implementation checks the request's
    // parameters, which carry no login, and refuses every Expose with `Enable anonymous access
    // for testing or set username/password.` (G567).
    let project = Project::new("authenticated", AUTHENTICATED_SERVER);
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level"] }));

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(refusals(&answer), Vec::new());
    assert_eq!(
        project.parsed(),
        with_list(before, "opcua", "expose", &["Main.Level"])
    );
}

#[test]
fn a_disabled_server_that_exposes_nothing_keeps_its_settings_and_gains_the_names() {
    // Specification 11: the stored section is read from runtime.toml and `enabled` is kept. The
    // server is disabled, listens on its own port and path, and exposes nothing, so the fleet
    // topology does not list it. A wrong implementation starts from what the running runtime or
    // the topology shows, writes their port, path or `enabled = true`, or refuses the server as
    // not configured.
    let project = Project::new("disabled", DISABLED_SERVER);
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level", "Main.Pump"] }));

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.parsed(),
        with_list(before, "opcua", "expose", &["Main.Level", "Main.Pump"])
    );
}

#[test]
fn an_ads_server_gains_exposed_and_writable_globals_and_keeps_its_client_routes() {
    // Specification 11: for the ADS server, `writable` names the globals that its clients may
    // write, and every other stored key stays, its client routes among them. A wrong
    // implementation drops the client routes, leaves `writable` out, or replaces the stored
    // `global.TankLevel`.
    let project = Project::new("ads-server", ADS_SERVER);
    let before = project.parsed();

    let answer = project.expose(
        "ads_server",
        json!({ "expose": ["global.Setpoint"], "writable": ["global.Setpoint"] }),
    );

    assert_eq!(answer["applied"], json!(true), "{answer}");
    let expected = with_list(
        with_list(
            before,
            "ads_server",
            "expose",
            &["global.TankLevel", "global.Setpoint"],
        ),
        "ads_server",
        "writable",
        &["global.Setpoint"],
    );
    assert_eq!(project.parsed(), expected);
}

#[test]
fn an_expose_for_a_runtime_toml_without_the_server_writes_nothing() {
    // Specification 11: a `runtime.toml` without the server's section is refused, and nothing is
    // written. A wrong implementation writes a section that holds only the names, a server that
    // the user never configured.
    let project = Project::new("no-server", "");
    let before = project.runtime_toml();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level"] }));

    assert_eq!(answer["applied"], json!(false), "{answer}");
    assert_eq!(
        refusals(&answer),
        vec![refusal(
            "protocol",
            "The OPC UA server is not configured in runtime.toml. Add it first."
        )]
    );
    assert_eq!(project.runtime_toml(), before);
}

#[test]
fn an_expose_of_another_protocol_or_of_another_setting_is_refused_and_writes_nothing() {
    // Specification 11: an `expose` only adds globals to a server's lists. A wrong implementation
    // writes an I/O driver, changes the stored login through an Expose, adds to a list that the
    // OPC UA server does not have, or writes a section without a chosen global.
    let project = Project::new("refused", ANONYMOUS_SERVER_WITH_LOGIN);
    let before = project.runtime_toml();
    let only_lists = "Expose adds only to this server's lists of globals.";
    let choose = "Choose at least one global to expose.";
    let not_a_list = "Give the globals as a list of names.";
    let not_a_server = vec![refusal(
        "action",
        "Only the OPC UA server and the ADS server expose globals.",
    )];
    let cases = [
        (
            "modbus_tcp",
            json!({ "expose": ["Main.Level"] }),
            not_a_server.clone(),
        ),
        (
            "opcua_client",
            json!({ "expose": ["Main.Level"] }),
            not_a_server.clone(),
        ),
        (
            "ads",
            json!({ "expose": ["Main.Level"] }),
            not_a_server.clone(),
        ),
        (
            "discovery",
            json!({ "expose": ["Main.Level"] }),
            not_a_server,
        ),
        (
            "opcua",
            json!({ "expose": ["Main.Pump"], "password": "replaced" }),
            vec![refusal("password", only_lists)],
        ),
        (
            "opcua",
            json!({ "writable": ["Main.Pump"] }),
            vec![refusal("writable", only_lists), refusal("expose", choose)],
        ),
        (
            "opcua",
            json!({ "expose": [] }),
            vec![refusal("expose", choose)],
        ),
        (
            "opcua",
            json!({ "expose": ["Main.Pump", " "] }),
            vec![refusal("expose", not_a_list)],
        ),
        (
            "opcua",
            json!({ "expose": "Main.Pump" }),
            vec![refusal("expose", not_a_list)],
        ),
    ];
    for (protocol, params, expected) in cases {
        let answer = project.expose(protocol, params.clone());
        assert_eq!(
            answer["applied"],
            json!(false),
            "{protocol} {params}: {answer}"
        );
        assert_eq!(refusals(&answer), expected, "{protocol} {params}");
        assert_eq!(project.runtime_toml(), before, "{protocol} {params}");
    }
    for sidecar in ["io.toml", "opcua_client.toml", "ads.toml"] {
        assert!(
            !project.root.join(sidecar).exists(),
            "an Expose of a client or driver writes no {sidecar}"
        );
    }
}
