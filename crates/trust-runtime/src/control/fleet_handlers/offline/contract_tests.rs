use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

use super::*;

static PROJECT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TestProject {
    root: PathBuf,
}

impl TestProject {
    fn new(label: &str) -> Self {
        let sequence = PROJECT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = trust_test_support::unique_temp_path(&format!(
            "trust-fleet-offline-{label}-{}-{sequence}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).expect("create test project");
        Self { root }
    }

    fn path(&self) -> &Path {
        self.root.as_path()
    }

    fn write(&self, relative: &str, content: impl AsRef<[u8]>) {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create fixture parent");
        }
        std::fs::write(path, content).expect("write fixture");
    }
}

impl Drop for TestProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn runtime_toml(extra: &str) -> String {
    format!(
        r#"
[bundle]
version = 1

[resource]
name = "offline-runtime"
cycle_interval_ms = 100

[runtime]
execution_backend = "vm"

[runtime.control]
endpoint = "tcp://127.0.0.1:9900"
mode = "production"
debug_enabled = false
auth_token = "offline-contract-test-token"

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

[runtime.web]
enabled = true
listen = "127.0.0.1:8080"
auth = "local"
tls = false

[runtime.discovery]
enabled = true
service_name = "truST"
advertise = true
interfaces = ["eth0"]

[runtime.mesh]
enabled = false
listen = "0.0.0.0:5200"
connect = []
tls = false
publish = []
subscribe = {{}}

[runtime.cloud]
profile = "dev"

[runtime.cloud.wan]
allow_write = []

{extra}
"#
    )
}

fn ads_toml() -> &'static str {
    r#"
[[connections]]
name = "line"
target_net_id = "5.23.91.12.1.1"
host = "192.0.2.10"
ams_port = 851
local_net_id = "192.0.2.100.1.1"
transport = "plain"
insecure_transport = true

[[connections.points]]
symbol = "MAIN.Ready"
var = "line_ready"
type = "BOOL"
"#
}

fn opcua_client_toml(password: &str) -> String {
    format!(
        r#"
[[connections]]
name = "line"
endpoint_url = "opc.tcp://192.0.2.10:4840/line"
security_policy = "basic256sha256"
security_mode = "sign_and_encrypt"
auth = "username"
username = "operator"
password = "{password}"

[[connections.points]]
var = "line_ready"
node_id = "ns=2;s=Ready"
type = "bool"
access = "read"
"#
    )
}

fn build(project: &TestProject) -> FleetTopology {
    build_project_fleet_topology(project.path()).expect("offline topology")
}

/// The mistakes that belong to a file, as the project's runtime names them.
fn problems(project: &TestProject) -> Vec<(String, Option<usize>, String)> {
    build(project).hosts[0].runtimes[0]
        .problems
        .iter()
        .map(|problem| (problem.file.clone(), problem.line, problem.message.clone()))
        .collect()
}

/// The connection `name` of the project's runtime: its health and its detail.
fn connection(project: &TestProject, name: &str) -> (String, String) {
    let topology = build(project);
    let endpoint = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.name == name)
        .unwrap_or_else(|| panic!("{name} is drawn"));
    (endpoint.health.clone(), endpoint.detail.clone())
}

fn serialized(project: &TestProject) -> Value {
    serde_json::to_value(build(project)).expect("serialize offline topology")
}

#[test]
fn fleet_offline_contract_missing_runtime_file_is_an_error() {
    let project = TestProject::new("missing-runtime");
    let error =
        build_project_fleet_topology(project.path()).expect_err("missing runtime must fail");
    assert!(error.contains("failed to load runtime.toml"), "{error}");
}

/// Specification 11 §6.8.1a, "A project with a mistake". Catches a canvas that loses every device
/// because of one line in `runtime.toml`.
#[test]
fn a_runtime_file_that_is_no_toml_keeps_the_runtime_and_its_devices() {
    let project = TestProject::new("malformed-runtime");
    project.write("runtime.toml", "[resource]\nname = \"Mixer\n");
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"192.0.2.7:502\" }\n",
    );
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    assert_eq!(
        runtime.name,
        project
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name"),
        "the folder names a runtime whose own name cannot be read"
    );
    assert_eq!(
        runtime
            .endpoints
            .iter()
            .filter(|endpoint| endpoint.kind == "field")
            .map(|e| e.address.as_deref())
            .collect::<Vec<_>>(),
        [Some("192.0.2.7:502")]
    );
    let problems = problems(&project);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(
        (problems[0].0.as_str(), problems[0].1),
        ("runtime.toml", Some(2))
    );
}

/// Specification 11 §6.8.1a. Catches a wrong cycle time that also hides the server beside it, and a
/// mistake that is reported for the wrong section.
#[test]
fn a_mistake_in_a_section_hides_no_other_section() {
    let project = TestProject::new("section-mistakes");
    let text = runtime_toml(
        "[runtime.opcua]\nenabled = true\nlisten = \"127.0.0.1:4840\"\nallow_anonymous = true\n",
    )
    .replacen("cycle_interval_ms = 100", "cycle_interval_ms = 0", 1)
    .replacen("advertise = true", "advertise = 7", 1);
    assert!(
        text.contains("cycle_interval_ms = 0\n") && text.contains("advertise = 7"),
        "the fixture has both mistakes"
    );
    project.write("runtime.toml", &text);
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    assert!(
        runtime
            .endpoints
            .iter()
            .any(|endpoint| endpoint.protocol == "opcua"),
        "{:?}",
        runtime.problems
    );
    let mut messages: Vec<String> = problems(&project)
        .into_iter()
        .map(|(file, line, message)| {
            assert_eq!((file.as_str(), line), ("runtime.toml", None));
            message
        })
        .collect();
    messages.sort();
    assert_eq!(messages.len(), 2, "each mistake is named: {messages:?}");
    assert!(
        messages
            .iter()
            .any(|message| message.contains("cycle_interval_ms")),
        "{messages:?}"
    );
}

#[test]
fn fleet_offline_contract_missing_optional_io_file_is_empty_driver_set() {
    let project = TestProject::new("missing-io");
    project.write("runtime.toml", runtime_toml(""));
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    assert!(runtime
        .endpoints
        .iter()
        .all(|endpoint| endpoint.kind != "field"));
}

/// Specification 11 §6.8.1a. Catches one wrong device that hides the others, and a device whose own
/// check fails only when the runtime starts.
#[test]
fn a_device_with_a_mistake_stays_beside_the_others_and_says_what_is_wrong() {
    let project = TestProject::new("io-mistakes");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        "[[io.drivers]]\nname = \"modbus-tcp\"\nparams = { address = \"192.0.2.7:502\" }\n\n\
         [[io.drivers]]\nname = \"mqtt\"\nparams = { broker = \"192.0.2.8:1883\" }\n\
         enabled = \"often\"\n\n\
         [[io.drivers]]\nname = \"modbus-tcp\"\nparams = { unit_id = 3 }\n",
    );
    let topology = build(&project);
    let endpoints: Vec<_> = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.kind == "field")
        .collect();
    assert_eq!(
        endpoints
            .iter()
            .map(|e| (e.protocol.as_str(), e.health.as_str()))
            .collect::<Vec<_>>(),
        [
            ("modbus_tcp", "configured_policy"),
            ("mqtt", "refused"),
            ("modbus_tcp", "refused")
        ]
    );
    assert!(
        endpoints[2].detail.contains("address"),
        "{}",
        endpoints[2].detail
    );
    assert_eq!(problems(&project), [], "each mistake belongs to its device");
}

/// Specification 11 §6.8.1a. Catches a mistake outside the devices that nobody is told of.
#[test]
fn a_mistake_in_io_toml_outside_the_devices_is_the_files() {
    let project = TestProject::new("malformed-io");
    project.write("runtime.toml", runtime_toml(""));
    project.write("io.toml", "[io]\ndrivers = 42");
    let problems = problems(&project);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "io.toml");
}

#[test]
fn fleet_offline_contract_runtime_and_host_are_configuration_only() {
    let project = TestProject::new("configuration-only");
    project.write("runtime.toml", runtime_toml(""));
    let topology = build(&project);
    assert_eq!(topology.schema_version, 4);
    assert_eq!(topology.hosts.len(), 1);
    let host = &topology.hosts[0];
    assert_eq!(host.source.as_deref(), Some("config"));
    assert_eq!(host.last_seen_ms, None);
    assert_eq!(host.temp_c, None);
    assert_eq!(host.uptime_s, None);
    assert_eq!(host.load, None);
    assert_eq!(host.runtimes.len(), 1);
    let runtime = &host.runtimes[0];
    assert_eq!(runtime.runtime_id, "offline-runtime");
    assert_eq!(runtime.mode, "stopped");
    assert_eq!(runtime.health, "configured_policy");
    assert_eq!(runtime.source.as_deref(), Some("config"));
    assert_eq!(runtime.last_seen_ms, None);
    assert_eq!(runtime.load, None);
    assert_eq!(
        runtime.control_endpoint.as_deref(),
        Some("tcp://127.0.0.1:9900")
    );
}

#[test]
fn fleet_offline_contract_service_endpoints_have_no_live_payload() {
    let project = TestProject::new("services");
    project.write("runtime.toml", runtime_toml(""));
    let topology = build(&project);
    let endpoints = &topology.hosts[0].runtimes[0].endpoints;
    assert_eq!(
        endpoints
            .iter()
            .map(|endpoint| endpoint.protocol.as_str())
            .collect::<Vec<_>>(),
        ["web", "discovery"]
    );
    for endpoint in endpoints {
        assert_eq!(endpoint.health, "configured_policy");
        assert!(endpoint.live.is_none());
        assert_eq!(endpoint.source.as_deref(), Some("config"));
        assert!(endpoint.owned);
        assert!(!endpoint.supports_test);
    }
}

#[test]
fn fleet_offline_contract_configured_io_order_and_policy_are_preserved() {
    let project = TestProject::new("io-order");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        r#"
[io]
drivers = [
  { name = "mqtt", params = { broker = "broker:1883", allow_insecure_remote = true } },
  { name = "modbus-tcp", params = { address = "192.0.2.8:502" } },
  { name = "gpio", enabled = false, params = {} },
]
"#,
    );
    let topology = build(&project);
    let field = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.kind == "field")
        .collect::<Vec<_>>();
    assert_eq!(
        field
            .iter()
            .map(|endpoint| endpoint.protocol.as_str())
            .collect::<Vec<_>>(),
        ["mqtt", "modbus_tcp", "gpio"]
    );
    assert_eq!(field[0].health, "configured_policy", "{}", field[0].detail);
    assert_eq!(field[1].health, "configured_policy", "{}", field[1].detail);
    assert_eq!(field[2].health, "disabled");
    assert!(field.iter().all(|endpoint| endpoint.live.is_none()));
    let broker = topology
        .links
        .iter()
        .find(|link| link.from == field[0].id)
        .unwrap();
    assert_eq!(broker.status, "configured_policy");
}

#[test]
fn fleet_offline_contract_disabled_driver_is_not_testable() {
    let project = TestProject::new("disabled-driver");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        r#"
[io]
drivers = [
  { name = "mqtt", enabled = false, params = { broker = "broker:1883" } },
]
"#,
    );
    let topology = build(&project);
    let mqtt = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "mqtt")
        .expect("MQTT endpoint");
    assert_eq!(mqtt.health, "disabled");
    assert!(!mqtt.supports_test);
    assert!(mqtt.live.is_none());
    let broker = topology
        .links
        .iter()
        .find(|link| link.from == mqtt.id)
        .unwrap();
    assert_eq!(broker.status, "disabled");
}

#[test]
fn fleet_offline_contract_io_secrets_are_redacted() {
    let secret = "offline-broker-password";
    let project = TestProject::new("io-secret");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        format!(
            r#"
[io]
drivers = [
  {{ name = "mqtt", params = {{ broker = "broker:1883", password = "{secret}" }} }},
]
"#
        ),
    );
    let payload = serialized(&project).to_string();
    assert!(!payload.contains(secret), "{payload}");
    assert!(payload.contains("<redacted>"), "{payload}");
}

#[test]
fn fleet_offline_contract_openot_is_policy_without_live_evidence() {
    let project = TestProject::new("openot");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.openot]
enabled = true
path = "openot.shm"
capacity = 4096
fence_mode = "fenced"
source = "st-fb"
producer_instances = ["Main.Telemetry"]
"#,
        ),
    );
    let topology = build(&project);
    let endpoint = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "openot")
        .expect("OpenOT endpoint");
    assert_eq!(endpoint.health, "configured_policy");
    assert!(endpoint.live.is_none());
    assert_eq!(endpoint.source.as_deref(), Some("config"));
}

#[test]
fn an_enabled_client_without_its_file_says_which_file_is_missing() {
    for (section, file) in [
        ("ads", "ads.toml"),
        ("opcua_client", "opcua_client.toml"),
        ("s7", "s7.toml"),
        ("enip", "enip.toml"),
    ] {
        let project = TestProject::new("sidecar-missing");
        project.write(
            "runtime.toml",
            runtime_toml(&format!("[runtime.{section}]\nenabled = true\n")),
        );
        assert_eq!(
            problems(&project),
            [(file.to_owned(), None, "the file is missing".to_owned())]
        );
    }
}

#[test]
fn fleet_offline_contract_disabled_ads_does_not_read_sidecar() {
    let project = TestProject::new("ads-disabled");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.ads]
enabled = false
config_path = "ads.toml"
"#,
        ),
    );
    project.write("ads.toml", "this is not valid ADS TOML");
    let topology = build(&project);
    assert!(topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .all(|endpoint| endpoint.protocol != "ads"));
}

#[test]
fn fleet_offline_contract_valid_ads_projects_endpoint_link_and_external() {
    let project = TestProject::new("ads-valid");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.ads]
enabled = true
config_path = "config/ads.toml"
"#,
        ),
    );
    project.write("config/ads.toml", ads_toml());
    let topology = build(&project);
    let endpoint = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "ads")
        .expect("ADS endpoint");
    assert_eq!(endpoint.health, "configured_policy");
    assert!(endpoint.supports_test);
    assert!(endpoint.live.is_none());
    assert!(topology
        .links
        .iter()
        .any(|link| link.protocol == "ads" && link.status == "configured_policy"));
    assert!(topology
        .external
        .iter()
        .any(|item| item.id == "external:ads:5.23.91.12.1.1"));
}

#[test]
fn fleet_offline_contract_disabled_opcua_client_does_not_read_sidecar() {
    let project = TestProject::new("opcua-disabled");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.opcua_client]
enabled = false
config_path = "opcua_client.toml"
"#,
        ),
    );
    project.write("opcua_client.toml", "this is not valid OPC UA TOML");
    let topology = build(&project);
    assert!(topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .all(|endpoint| endpoint.protocol != "opcua_client"));
}

/// Specification 11 §6.8.1a. Catches a client that is turned off and vanishes, so that nobody can turn
/// it on again, and a mistake in a file that the runtime does not read.
#[test]
fn a_client_that_is_turned_off_keeps_its_connections_in_the_picture() {
    let project = TestProject::new("clients-off");
    project.write(
        "runtime.toml",
        runtime_toml(
            "[runtime.ads]\nenabled = false\n[runtime.opcua_client]\nenabled = false\n\
             [runtime.s7]\nenabled = false\n[runtime.enip]\nenabled = false\n",
        ),
    );
    project.write("ads.toml", ads_toml());
    project.write("opcua_client.toml", opcua_client_toml("secret"));
    project.write(
        "s7.toml",
        "[[connections]]\nname = \"press\"\nhost = \"192.0.2.20\"\nrack = 0\nslot = 1\n",
    );
    project.write("enip.toml", "[[connections]]\nname = \"scale\"\n");
    let topology = build(&project);
    let runtime = &topology.hosts[0].runtimes[0];
    let mut off: Vec<&str> = runtime
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.health == "disabled")
        .map(|endpoint| endpoint.protocol.as_str())
        .collect();
    off.sort_unstable();
    assert_eq!(off, ["ads", "enip", "opcua_client", "s7"]);
    assert_eq!(runtime.problems, []);
    let links: Vec<(&str, &str)> = topology
        .links
        .iter()
        .map(|link| (link.protocol.as_str(), link.status.as_str()))
        .collect();
    assert_eq!(links, [("ads", "disabled"), ("opcua_client", "disabled")]);
}

#[test]
fn fleet_offline_contract_valid_opcua_client_never_serializes_credentials() {
    let secret = "offline-opcua-password";
    let project = TestProject::new("opcua-valid");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.opcua_client]
enabled = true
config_path = "config/opcua_client.toml"
"#,
        ),
    );
    project.write("config/opcua_client.toml", opcua_client_toml(secret));
    let payload = serialized(&project);
    let text = payload.to_string();
    assert!(!text.contains(secret), "{text}");
    assert!(!text.contains("operator"), "{text}");
    let endpoint = payload["hosts"][0]["runtimes"][0]["endpoints"]
        .as_array()
        .and_then(|endpoints| {
            endpoints
                .iter()
                .find(|endpoint| endpoint["protocol"] == "opcua_client")
        })
        .expect("OPC UA client endpoint");
    assert_eq!(endpoint["health"], "configured_policy");
    assert_eq!(endpoint["supports_test"], true);
    assert!(endpoint.get("live").is_none());
}

/// Specification 11 §6.8.1a. Catches a password in the reason of a refusal, a refused connection that
/// hides the good one, and a refused one that a form would write back without its points.
#[test]
fn a_refused_client_connection_stands_beside_the_good_one_without_its_login() {
    let secret = "malformed-sidecar-secret";
    let project = TestProject::new("sidecar-secret-error");
    project.write(
        "runtime.toml",
        runtime_toml("[runtime.opcua_client]\nenabled = true\n"),
    );
    project.write(
        "opcua_client.toml",
        format!(
            "{}\n[[connections]]\nname = \"press\"\nendpoint_url = \"opc.tcp://192.0.2.11:4840\"\n\
             auth = \"username\"\nusername = \"operator\"\npassword = [\"{secret}\"]\n",
            opcua_client_toml(secret)
        ),
    );
    let topology = build(&project);
    let endpoint = topology.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .find(|endpoint| endpoint.protocol == "opcua_client")
        .expect("the client is drawn");
    assert_eq!(endpoint.health, "refused");
    let params = endpoint.params.as_ref().expect("params");
    let names = |key: &str| {
        params[key]
            .as_array()
            .expect("a list")
            .iter()
            .map(|entry| entry["name"].as_str().expect("a name").to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names("connections").len(), 1);
    assert_eq!(names("refused_connections"), ["press"]);
    assert_eq!(params["refused_connections"][0]["index"], 1);
    assert_eq!(
        params["refused_connections"][0]["address"],
        "opc.tcp://192.0.2.11:4840"
    );
    let told = serialized(&project).to_string();
    assert!(
        !told.contains(secret) && !told.contains("operator"),
        "{told}"
    );
}

#[test]
fn fleet_offline_contract_absolute_sidecar_path_is_rejected_before_read() {
    let project = TestProject::new("absolute-sidecar-project");
    let external = TestProject::new("absolute-sidecar-external");
    external.write("ads.toml", ads_toml());
    let escaped_path = toml::Value::String(
        external
            .path()
            .join("ads.toml")
            .to_string_lossy()
            .into_owned(),
    )
    .to_string();
    project.write(
        "runtime.toml",
        runtime_toml(
            format!(
                r#"
[runtime.ads]
enabled = true
config_path = {escaped_path}
"#,
            )
            .as_str(),
        ),
    );
    let problems = problems(&project);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].0, "runtime.toml");
    assert!(problems[0].2.contains("confined"), "{problems:?}");
    assert!(
        !build(&project).hosts[0].runtimes[0]
            .endpoints
            .iter()
            .any(|endpoint| endpoint.protocol == "ads"),
        "the file outside the project was read"
    );
}

#[test]
fn fleet_offline_contract_top_level_discovered_population_is_absent() {
    let project = TestProject::new("no-discovered");
    project.write("runtime.toml", runtime_toml(""));
    let payload = serialized(&project);
    assert!(payload.get("discovered").is_none());
}

#[test]
fn fleet_offline_contract_links_are_sorted_by_stable_id() {
    let project = TestProject::new("sorted-links");
    project.write("runtime.toml", runtime_toml(""));
    project.write(
        "io.toml",
        r#"
[io]
drivers = [
  { name = "modbus-tcp", params = { address = "plc:502" } },
  { name = "mqtt", params = { broker = "broker:1883" } },
  { name = "ethercat", params = { adapter = "eth0" } },
]
"#,
    );
    let topology = build(&project);
    let ids = topology
        .links
        .iter()
        .map(|link| link.id.as_deref())
        .collect::<Vec<_>>();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
}

#[test]
fn offline_industrial_links() {
    // Specification 11 §6.8.1a: a stopped project has one named client per enabled cyclic
    // connection. Matching names on different protocols cannot collide or prove a connection.
    let project = TestProject::new("industrial");
    project.write(
        "runtime.toml",
        runtime_toml(
            r#"
[runtime.s7]
enabled = true
config_path = "machines/press.toml"
[runtime.enip]
enabled = true
"#,
        ),
    );
    project.write(
        "machines/press.toml",
        r#"
[[connections]]
name = "line"
host = "press.local"
slot = 1
[[connections.points]]
var = "speed"
address = "DB10.DBD4"
type = "REAL"
"#,
    );
    project.write(
        "enip.toml",
        r#"
[[connections]]
name = "line"
host = "192.0.2.2"
port = 44820
[[connections.points]]
var = "speed"
tag = "Line_Speed"
"#,
    );
    let topology = build(&project);
    let endpoints = &topology.hosts[0].runtimes[0].endpoints;
    // The settings are complete: specification 51 §4 and specification 50 §5 give the values that
    // the files leave out.
    let press = json!({
        "link": "s7:line", "name": "line", "host": "press.local", "port": 102, "rack": 0, "slot": 1,
        "connection_type": "pg", "pdu_size": 960, "cycle_ms": 100, "timeout_ms": 5000,
        "retry_ms": 5000,
        "points": [
            {"var": "speed", "address": "DB10.DBD4", "type": "REAL", "access": "read"},
        ],
    });
    let line = json!({
        "link": "enip:line", "name": "line", "host": "192.0.2.2", "port": 44820, "slot": 0,
        "cycle_ms": 100, "timeout_ms": 1000, "retry_ms": 5000,
        "points": [{"var": "speed", "tag": "Line_Speed", "access": "read"}],
    });
    for (protocol, address, settings) in [
        ("s7", "press.local:102", press),
        ("enip", "192.0.2.2:44820", line),
    ] {
        let client = endpoints
            .iter()
            .find(|e| e.protocol == protocol)
            .expect("a client");
        assert_eq!(
            client.id,
            format!("endpoint:offline-runtime:{protocol}:line")
        );
        assert_eq!(client.name, "line");
        assert_eq!(client.kind, "client");
        assert_eq!(client.role.as_deref(), Some("client"));
        assert_eq!(client.address.as_deref(), Some(address));
        assert_eq!(client.health, "configured_policy", "{}", client.detail);
        assert_eq!(client.source.as_deref(), Some("config"));
        assert_eq!(client.params, Some(settings));
        assert!(!client.supports_test && !client.owned && client.live.is_none());
    }
    assert!(topology.links.is_empty() && topology.external.is_empty());
    assert!(!endpoints.iter().any(|e| e.protocol == "enip_msg"));
    project.write(
        "runtime.toml",
        runtime_toml("\n[runtime.s7]\nenabled = false\nconfig_path = \"machines/press.toml\"\n"),
    );
    let off = build(&project);
    let clients: Vec<&str> = off.hosts[0].runtimes[0]
        .endpoints
        .iter()
        .filter(|e| matches!(e.protocol.as_str(), "s7" | "enip"))
        .map(|e| e.health.as_str())
        .collect();
    assert_eq!(clients, ["disabled", "disabled"], "a client that is off stays drawn");
}

#[test]
fn offline_industrial_links_refuse_paths_and_do_not_echo_credentials() {
    // An unsafe path, parser failure or a login in a host must never disclose its contents.
    let project = TestProject::new("industrial-refusals");
    for protocol in ["s7", "enip"] {
        project.write(
            "runtime.toml",
            runtime_toml(&format!(
                "[runtime.{protocol}]\nenabled = true\nconfig_path = \"../outside.toml\""
            )),
        );
        let refused = problems(&project);
        assert!(refused[0].2.contains("confined"), "{refused:?}");
        project.write(
            "runtime.toml",
            runtime_toml(&format!("[runtime.{protocol}]\nenabled = true")),
        );
        let path = format!("{protocol}.toml");
        for text in [
            "password = \"private-fixture\"",
            "[[connections]]\nname = \"line\"\nhost = \"private-fixture@plc\"\n[[connections.points]]\nvar = \"speed\"\ntag = \"Speed\"",
        ] {
            project.write(&path, text);
            let told = serialized(&project).to_string();
            assert!(!told.contains("private-fixture"), "{told}");
        }
    }
}

/// Specification 11 §6.8.1a. Catches an S7 connection that vanishes from the canvas because one of its
/// settings is missing.
#[test]
fn an_unfinished_industrial_connection_is_drawn_with_what_it_needs() {
    let project = TestProject::new("industrial-unfinished");
    project.write(
        "runtime.toml",
        runtime_toml("[runtime.s7]\nenabled = true\n"),
    );
    project.write(
        "s7.toml",
        "[[connections]]\nname = \"press\"\nhost = \"192.0.2.5\"\nrack = 0\nslot = 1\n\n\
         [[connections]]\nname = \"mixer\"\nhost = \"192.0.2.6\"\n",
    );
    let (health, detail) = connection(&project, "press");
    assert_eq!(health, "configured_policy", "{detail}");
    let (health, detail) = connection(&project, "mixer");
    assert_eq!(health, "refused");
    assert!(
        !detail.is_empty() && !detail.contains("connection 'mixer'"),
        "{detail}"
    );
}
