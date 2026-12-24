//! `comm.apply` `expose` through the in-process entry that Devices & Connections writes a
//! project's files with (specification 11, "Communication apply mutation and security";
//! checklist G567). Every expected value is the stored file with only the named globals added.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use smol_str::SmolStr;

use crate::bundle_template::render_runtime_toml;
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
        Self::with_runtime_toml(label, &format!("{BASE}{servers}"))
    }

    /// A project folder whose runtime.toml is `text`.
    fn with_runtime_toml(label: &str, text: &str) -> Self {
        let id = NEXT_PROJECT_ID.fetch_add(1, Ordering::Relaxed);
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-comm-expose-{}-{label}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create the project");
        fs::write(root.join("runtime.toml"), text).expect("write runtime.toml");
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
    // Specification 11: an `expose` appends each name that the list does not hold yet, taken
    // without its surrounding blanks, and keeps every other stored key, the server's login among
    // them. The server allows anonymous access and stores an HMI panel's login. A wrong
    // implementation writes the section from the request, as an upsert does, which deletes the
    // stored login (G567), lists `Main.Level` twice, or stores a name with its blanks.
    let project = Project::new("anonymous", ANONYMOUS_SERVER_WITH_LOGIN);
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": [" Main.Level", "Main.Pump "] }));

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
    // parameters, which carry no login, and refuses every Expose with `Set a user name and a
    // password, or allow clients without a login.` (G567).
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
    // Specification 11: where runtime.toml stores no section for the server or does not exist,
    // an `expose` is refused on `protocol`, and nothing is written. A wrong implementation writes
    // a section that holds only the names, a server that the user never configured, or, for a
    // missing runtime.toml, the template that stands in for it when another action writes.
    for (protocol, refused) in [
        (
            "opcua",
            "The OPC UA server is not configured in runtime.toml. Add it first.",
        ),
        (
            "ads_server",
            "The ADS server is not configured in runtime.toml. Add it first.",
        ),
    ] {
        let project = Project::new("no-server", "");
        let before = project.runtime_toml();

        let answer = project.expose(protocol, json!({ "expose": ["Main.Level"] }));

        assert_eq!(answer["applied"], json!(false), "{protocol}: {answer}");
        assert_eq!(refusals(&answer), vec![refusal("protocol", refused)]);
        assert_eq!(project.runtime_toml(), before, "{protocol}");

        fs::remove_file(project.root.join("runtime.toml")).expect("remove runtime.toml");
        let answer = project.expose(protocol, json!({ "expose": ["Main.Level"] }));

        assert_eq!(answer["applied"], json!(false), "{protocol}: {answer}");
        assert_eq!(refusals(&answer), vec![refusal("protocol", refused)]);
        assert!(
            !project.root.join("runtime.toml").exists(),
            "{protocol}: no runtime.toml is written"
        );
    }
}

#[test]
fn the_products_template_server_gains_the_names_and_stays_disabled() {
    // Specification 11: the runtime checks runtime.toml as it loads it, not as a form's fields
    // are checked, since an `expose` changes no setting. The product's template stores a disabled
    // OPC UA server without anonymous access or a login, which the runtime loads. A wrong
    // implementation checks the section as the server's form is checked and refuses it with
    // `Set a user name and a password, or allow clients without a login.`
    let project = Project::with_runtime_toml(
        "template",
        &render_runtime_toml(&SmolStr::new("expose-runtime"), 10),
    );
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level"] }));

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.parsed(),
        with_list(before, "opcua", "expose", &["Main.Level"])
    );
}

#[test]
fn a_server_that_leaves_its_address_to_the_defaults_gains_the_names() {
    // Specification 11 and the runtime.toml reference's defaults: a server section may leave
    // `listen`, `endpoint_path` and `namespace_uri` out, and the runtime loads it with their
    // defaults. A wrong implementation checks the section as the server's form is checked, which
    // requires each of them, and refuses the `expose`.
    let project = Project::new(
        "defaults",
        "\n[runtime.opcua]\nenabled = true\nallow_anonymous = true\n\
         security_policy = \"none\"\nsecurity_mode = \"none\"\n",
    );
    let before = project.parsed();

    let answer = project.expose("opcua", json!({ "expose": ["Main.Level"] }));

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.parsed(),
        with_list(before, "opcua", "expose", &["Main.Level"])
    );
}

#[test]
fn a_dry_run_expose_writes_nothing() {
    // Specification 11: a dry run performs the same validation without writing. A wrong
    // implementation writes the names.
    let project = Project::new("dry-run", ANONYMOUS_SERVER_WITH_LOGIN);
    let before = project.runtime_toml();

    let answer = apply_project_value(
        &project.root,
        json!({
            "protocol": "opcua",
            "action": "expose",
            "dry_run": true,
            "params": { "expose": ["Main.Pump"] },
        }),
    )
    .expect("comm.apply answers");

    assert_eq!(answer["applied"], json!(false), "{answer}");
    assert_eq!(answer["lifecycle_effect"], json!("validate_only"));
    assert_eq!(project.runtime_toml(), before);
}

#[test]
fn a_runtime_toml_that_the_runtime_does_not_load_is_refused_and_kept() {
    // Specification 11: a file that the runtime does not load is refused, and nothing is
    // written. The stored `expose` is a name, not a list, so the runtime does not load the file;
    // for the ADS server, the runtime.toml reference requires every writable global to be
    // exposed. A wrong implementation replaces the stored value with a list, or writes a writable
    // global that the server does not expose.
    let broken = Project::new(
        "stored-name",
        &ANONYMOUS_SERVER_WITH_LOGIN
            .replace("expose = [\"Main.Level\"]", "expose = \"Main.Level\""),
    );
    assert!(broken.runtime_toml().contains("expose = \"Main.Level\""));
    let ads = Project::new("ads-not-covered", ADS_SERVER);
    for (project, protocol, params) in [
        (&broken, "opcua", json!({ "expose": ["Main.Pump"] })),
        (
            &ads,
            "ads_server",
            json!({ "expose": ["global.Setpoint"], "writable": ["global.Flow"] }),
        ),
    ] {
        let before = project.runtime_toml();

        let answer = project.expose(protocol, params);

        assert_eq!(answer["applied"], json!(false), "{protocol}: {answer}");
        let fields: Vec<String> = refusals(&answer)
            .into_iter()
            .map(|(field, _)| field)
            .collect();
        assert_eq!(fields, ["_"], "{protocol}: {answer}");
        assert_eq!(project.runtime_toml(), before, "{protocol}");
    }
}

#[test]
fn an_empty_list_of_writable_globals_adds_no_list() {
    // Specification 11: an `expose` appends to a list the names that it does not hold yet and
    // leaves the rest of the section as stored. This ADS server stores no `writable` list, and
    // the request names no writable global. A wrong implementation writes an empty `writable`.
    let without_writable = ADS_SERVER.replace("writable = []\n", "");
    assert_ne!(
        without_writable, ADS_SERVER,
        "the fixture stores `writable = []`"
    );
    let project = Project::new("ads-no-writable", &without_writable);
    let before = project.parsed();

    let answer = project.expose(
        "ads_server",
        json!({ "expose": ["global.Setpoint"], "writable": [] }),
    );

    assert_eq!(answer["applied"], json!(true), "{answer}");
    assert_eq!(
        project.parsed(),
        with_list(
            before,
            "ads_server",
            "expose",
            &["global.TankLevel", "global.Setpoint"]
        )
    );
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
            json!(["Main.Pump"]),
            vec![refusal("params", "Parameters must be an object.")],
        ),
        (
            "opcua",
            json!({ "expose": ["Main.Pump"], "password": "replaced" }),
            vec![refusal("password", only_lists)],
        ),
        (
            "opcua",
            json!({ "writable": ["Main.Pump"] }),
            vec![refusal("expose", choose), refusal("writable", only_lists)],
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
        // The specification gives no order of the refusals.
        let mut refused = refusals(&answer);
        refused.sort();
        assert_eq!(refused, expected, "{protocol} {params}");
        assert_eq!(project.runtime_toml(), before, "{protocol} {params}");
    }
    for sidecar in ["io.toml", "opcua_client.toml", "ads.toml"] {
        assert!(
            !project.root.join(sidecar).exists(),
            "an Expose of a client or driver writes no {sidecar}"
        );
    }
}
