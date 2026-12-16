//! The canvas's `Add channels` and Expose change the connection whose pane they came from
//! (specification 25 §5.8; checklist G556): the channels go on the bus that the pane browsed, by
//! its `io.toml` instance and from the parameters that the project's files hold, and the globals
//! on the server's section as the files hold it. Every expected value is written out from the
//! project's files and the runtime's reports below.

use serde_json::{json, Value};

use super::tests::{act_json, answered, endpoint, fleet_of, report, runtime as named};
use super::{CanvasFleet, CanvasReply};
use crate::test_project::{runtime_toml, TempFolder};
use crate::texts::forms as form_texts;
use crate::texts::plans as plan_texts;

/// What `comm.apply` says of a connection that changed since the canvas showed it (specification
/// 11, communication apply mutation).
const CONNECTION_CHANGED: &str = "This connection changed since it was shown; open it again.";

/// A loopback driver, then the packing line's `EtherCAT` bus on `eth0`, which has one channel
/// selected, then the palletizer's bus on `eth1`, which is disabled.
const TWO_BUSES: &str = "[[io.drivers]]\nname = \"loopback\"\n\n\
    [[io.drivers]]\nname = \"ethercat\"\n\
    params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel1\"] }\n\n\
    [[io.drivers]]\nname = \"ethercat\"\nenabled = false\n\
    params = { adapter = \"eth1\", timeout_ms = 300 }\n";

/// The OPC UA server section of `runtime.toml`: port 4840, publishing `Level`, anonymous access.
const OPCUA_SERVER: &str = "[runtime.opcua]\nenabled = true\nlisten = \"127.0.0.1:4840\"\n\
    endpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\npublish_interval_ms = 250\n\
    max_nodes = 128\nexpose = [\"Level\"]\nsecurity_policy = \"none\"\nsecurity_mode = \"none\"\n\
    allow_anonymous = true\n";

/// An OPC UA server section that allows anonymous access and stores the login of an HMI panel.
const OPCUA_SERVER_WITH_LOGIN: &str =
    "[runtime.opcua]\nenabled = true\nlisten = \"127.0.0.1:4840\"\n\
    endpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\npublish_interval_ms = 250\n\
    max_nodes = 128\nexpose = [\"Level\"]\nsecurity_policy = \"none\"\nsecurity_mode = \"none\"\n\
    allow_anonymous = true\nusername = \"operator\"\npassword = \"stored-secret\"\n";

/// An OPC UA server section that only its stored login may use, over an encrypted channel.
const OPCUA_SERVER_REQUIRING_LOGIN: &str = "[runtime.opcua]\nenabled = true\n\
    listen = \"127.0.0.1:4840\"\nendpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\n\
    publish_interval_ms = 250\nmax_nodes = 128\nexpose = [\"Level\"]\n\
    security_policy = \"basic256sha256\"\nsecurity_mode = \"sign_and_encrypt\"\n\
    allow_anonymous = false\nusername = \"operator\"\npassword = \"stored-secret\"\n";

/// The OPC UA server section of the product's template (`render_runtime_toml`): disabled, on
/// port 4840, without anonymous access or a login, and exposing nothing, so that the project's
/// topology does not list it.
const TEMPLATE_OPCUA_SERVER: &str = "[runtime.opcua]\nenabled = false\nlisten = \"0.0.0.0:4840\"\n\
    endpoint_path = \"/\"\nnamespace_uri = \"urn:trust:runtime\"\npublish_interval_ms = 250\n\
    max_nodes = 128\nexpose = []\nsecurity_policy = \"basic256sha256\"\n\
    security_mode = \"sign_and_encrypt\"\nallow_anonymous = false\n";

/// An ADS server section with one exposed global, none writable, and the route of one client.
const ADS_SERVER: &str = "[runtime.ads_server]\nenabled = true\nlisten = \"127.0.0.1\"\n\
    ams_net_id = \"127.0.0.1.1.1\"\nads_port = 851\ninsecure_transport = true\n\
    writes_enabled = true\nsymbol_namespace = \"\"\nexpose = [\"global.TankLevel\"]\nwritable = []\n\n\
    [[runtime.ads_server.clients]]\nams_net_id = \"127.0.0.1.1.100\"\nsource_ip = \"127.0.0.1\"\n";

/// The `runtime.toml` of the runtime `line` with the OPC UA server section [`OPCUA_SERVER`].
fn runtime_with_opcua() -> String {
    format!(
        "{}\n{OPCUA_SERVER}",
        runtime_toml("line", "unix:///tmp/trust-canvas-plans.sock", None)
    )
}

/// The parameters of each connection of `protocol` that the files of `project` configure, in their
/// order: what a runtime started from those files reports of them.
pub(super) fn configured_params(project: &TempFolder, protocol: &str) -> Vec<Value> {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let params: Vec<Value> = super::comm::endpoints_of(&configured, protocol)
        .into_iter()
        .map(|endpoint| endpoint.get("params").cloned().unwrap_or(Value::Null))
        .collect();
    params
}

/// A project of the runtime `line` whose `io.toml` is `io`.
pub(super) fn project_of(label: &str, io: &str) -> TempFolder {
    let project = TempFolder::new(label);
    project.write("io.toml", io);
    project.write(
        "runtime.toml",
        &runtime_toml("line", "unix:///tmp/trust-canvas-plans.sock", None),
    );
    project
}

/// The canvas of `project` online with no runtime answering, which draws the project's stopped
/// runtime `line` from its files.
pub(super) fn stopped(project: &TempFolder) -> CanvasFleet {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    fleet_of(json!({ "project": configured, "run_mode": "online" }))
}

/// The canvas of `project` while the simulator runs it and reports `running`, its connections.
fn simulated(project: &TempFolder, running: &[Value]) -> CanvasFleet {
    let configured = trust_runtime::control::offline_fleet_topology_json(&project.path)
        .expect("the project's topology");
    let this_computer = configured["hosts"][0]["host_id"]
        .as_str()
        .expect("the host of the project's configuration")
        .to_owned();
    fleet_of(json!({
        "project": configured,
        "primary": answered("unix:///tmp/trust-sim.sock", "Simulator",
            report(&this_computer, "10.0.0.2", "line", "connected", running)),
        "simulator_endpoint": "unix:///tmp/trust-sim.sock",
        "run_mode": "simulate",
    }))
}

/// A connection that the simulator reports, with its parameters.
pub(super) fn reported(id: &str, protocol: &str, params: Value) -> Value {
    let mut connection = endpoint(id, protocol, protocol, "connected", "Connected.");
    connection["params"] = params;
    connection
}

/// The JSON of each connection of `protocol` of the runtime `runtime` on `fleet`, as the canvas
/// sends it to the inspector, whose browse pane names it.
pub(super) fn drawn(fleet: &CanvasFleet, runtime: &str, protocol: &str) -> Vec<Value> {
    named(fleet, runtime)
        .endpoints
        .iter()
        .filter(|endpoint| endpoint.protocol == protocol)
        .map(|endpoint| serde_json::to_value(endpoint).expect("the connection's JSON"))
        .collect()
}

/// What the canvas sends of the pane of `node`: its identity, the view's word on whether it is the
/// open project's, and the parameters that the view gave it.
pub(super) fn source_of(node: &Value) -> Value {
    json!({
        "connection": node["id"],
        "project": node["project"],
        "expected_params": node["params"],
        "project_params": node["projectParams"],
    })
}

/// `Add channels` of `paths` in the pane of the bus `node`, which browsed the running runtime's
/// parameters of it, else nothing (`openNode`, `useBrowseSession.ts`).
fn add_channels(project: &TempFolder, node: &Value, paths: &[&str]) -> CanvasReply {
    let mut args = source_of(node);
    args["target"] = if node["params"].is_object() {
        node["params"].clone()
    } else {
        json!({})
    };
    args["paths"] = json!(paths);
    act_json(json!({ "op": "ethercat_channels", "project": project.path, "args": args }))
}

/// `Add channels` of `paths` in the pane of a `SubDevice` that a search found, `found`.
fn add_found_channels(project: &TempFolder, found: &Value, paths: &[&str]) -> CanvasReply {
    act_json(json!({
        "op": "ethercat_channels",
        "project": project.path,
        "args": { "target": found, "paths": paths },
    }))
}

/// Each driver of the `io.toml` text `text`: its name, whether it is enabled, and its parameters.
fn drivers_of(text: &str) -> Vec<(String, bool, toml::Value)> {
    let io: toml::Table = text.parse().expect("io.toml is TOML");
    io["io"]["drivers"]
        .as_array()
        .expect("the drivers")
        .iter()
        .map(|driver| {
            (
                driver["name"].as_str().expect("a name").to_owned(),
                driver
                    .get("enabled")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(true),
                driver
                    .get("params")
                    .cloned()
                    .unwrap_or_else(|| toml::Value::Table(toml::Table::new())),
            )
        })
        .collect()
}

/// The text of the project's file `name`.
fn read(project: &TempFolder, name: &str) -> String {
    std::fs::read_to_string(project.join(name)).expect("read the project's file")
}

/// A project of the runtime `line` whose `runtime.toml` holds the server section `server`.
fn project_with_server(label: &str, server: &str) -> TempFolder {
    let project = TempFolder::new(label);
    project.write(
        "runtime.toml",
        &format!(
            "{}\n{server}",
            runtime_toml("line", "unix:///tmp/trust-canvas-plans.sock", None)
        ),
    );
    project
}

/// `runtime.toml` of `project` as TOML.
fn parsed(project: &TempFolder) -> toml::Table {
    read(project, "runtime.toml")
        .parse()
        .expect("runtime.toml is TOML")
}

/// `table` with the list `list` of the section `[runtime.<section>]` set to `names`.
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

/// Expose of `paths`, with Allow writes `writable`, in the pane of the server of `protocol` that
/// the canvas of the stopped project draws from its files.
fn expose_on_stopped(
    project: &TempFolder,
    protocol: &str,
    paths: &[&str],
    writable: bool,
) -> CanvasReply {
    let servers = drawn(&stopped(project), "line", protocol);
    assert_eq!(servers.len(), 1, "{servers:?}");
    let mut args = source_of(&servers[0]);
    args["protocol"] = json!(protocol);
    args["paths"] = json!(paths);
    args["writable"] = json!(writable);
    act_json(json!({ "op": "expose", "project": project.path, "args": args }))
}

/// The notice of `reply`: its tone and text.
fn notice(reply: &CanvasReply) -> Option<(&str, &str)> {
    reply
        .notice
        .as_ref()
        .map(|notice| (notice.tone, notice.text.as_str()))
}

#[test]
fn channels_chosen_on_the_second_bus_are_written_on_the_second_bus() {
    // Specification 25 §5.8 (checklist G556). The project holds a loopback driver, the packing
    // bus on eth0 with one channel selected, and the palletizer's bus on eth1, disabled. Channels
    // chosen in the second bus's pane, each trimmed, once and sorted, become its selection: eth1
    // keeps its timeout 300 and stays disabled, and the loopback driver and the eth0 bus stay as
    // they were. A wrong implementation writes the second bus's settings and channels over the
    // first (an upsert that names no instance), enables the disabled bus, keeps a duplicate or a
    // blank, or writes the channels in the order chosen.
    let project = project_of("canvas-plans-second-bus", TWO_BUSES);
    let buses = drawn(&stopped(&project), "line", "ethercat");
    assert_eq!(buses.len(), 2, "{buses:?}");
    assert_eq!(buses[1]["projectParams"]["adapter"], json!("eth1"));

    let reply = add_channels(
        &project,
        &buses[1],
        &[
            " ethercat.slot2.channel3 ",
            "ethercat.slot2.channel0",
            "ethercat.slot2.channel3",
            "  ",
        ],
    );

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        notice(&reply),
        Some(("info", "2 EtherCAT channels selected. Restart to apply."))
    );
    assert_eq!(
        drivers_of(&read(&project, "io.toml")),
        drivers_of(
            "[[io.drivers]]\nname = \"loopback\"\n\n\
             [[io.drivers]]\nname = \"ethercat\"\n\
             params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel1\"] }\n\n\
             [[io.drivers]]\nname = \"ethercat\"\nenabled = false\n\
             params = { adapter = \"eth1\", timeout_ms = 300, selected_channels = [\"ethercat.slot2.channel0\", \"ethercat.slot2.channel3\"] }\n"
        )
    );
}

#[test]
fn channels_added_to_a_bus_keep_the_channels_that_it_selected_before() {
    // Specification 25 §5.8 (checklist G565): `Add channels` adds the chosen channels to the bus's
    // selection, each once and sorted, as Expose adds globals to a server's lists, and its notice
    // counts the channels chosen. The packing bus on eth0 selects channel 1 of slot 1; channel 0
    // chosen in its pane joins it, before it: the bus selects channels 0 and 1, and the other
    // drivers stay as they were. A wrong implementation writes only the chosen channel, so that
    // choosing one more channel drops every channel chosen before (as until G565), or keeps
    // channel 1 twice or after channel 0's place.
    let project = project_of("canvas-plans-add-to-selection", TWO_BUSES);
    let buses = drawn(&stopped(&project), "line", "ethercat");
    assert_eq!(buses[0]["projectParams"]["adapter"], json!("eth0"));

    let reply = add_channels(&project, &buses[0], &["ethercat.slot1.channel0"]);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        notice(&reply),
        Some(("info", "1 EtherCAT channel selected. Restart to apply."))
    );
    assert_eq!(
        drivers_of(&read(&project, "io.toml")),
        drivers_of(
            "[[io.drivers]]\nname = \"loopback\"\n\n\
             [[io.drivers]]\nname = \"ethercat\"\n\
             params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel0\", \"ethercat.slot1.channel1\"] }\n\n\
             [[io.drivers]]\nname = \"ethercat\"\nenabled = false\n\
             params = { adapter = \"eth1\", timeout_ms = 300 }\n"
        )
    );
}

#[test]
fn channels_start_from_the_settings_that_the_projects_files_hold() {
    // Specification 25 §5.8 and §5.9. The project's files hold the bus on eth0 with timeout 250;
    // the simulator runs it with timeout 400, which the pane browsed. The channels are written on
    // the bus from the files' settings: its timeout stays 250. A wrong implementation starts from
    // the running runtime's parameters: it writes timeout 400 over the project's 250, or, naming
    // them as the parameters shown, is refused as a bus that changed.
    let project = project_of(
        "canvas-plans-files-settings",
        "[[io.drivers]]\nname = \"ethercat\"\nparams = { adapter = \"eth0\", timeout_ms = 250 }\n",
    );
    let fleet = simulated(
        &project,
        &[reported(
            "endpoint:RESOURCE:ethercat",
            "ethercat",
            json!({ "adapter": "eth0", "timeout_ms": 400 }),
        )],
    );
    let buses = drawn(&fleet, "Simulator", "ethercat");
    assert_eq!(buses.len(), 1, "{buses:?}");
    assert_eq!(buses[0]["project"], json!(true));
    assert_eq!(buses[0]["params"]["timeout_ms"], json!(400));

    let reply = add_channels(&project, &buses[0], &["ethercat.slot1.channel0"]);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        drivers_of(&read(&project, "io.toml")),
        drivers_of(
            "[[io.drivers]]\nname = \"ethercat\"\n\
             params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel0\"] }\n"
        )
    );
}

#[test]
fn a_bus_that_moved_since_the_canvas_showed_it_is_refused() {
    // Specification 25 §5.8 and §5.9. The canvas shows the eth0 bus as the second driver; then a
    // text editor removes the loopback driver before it, so that the second driver is the eth1 bus.
    // The channels chosen in the eth0 bus's pane are refused with nothing written. A wrong
    // implementation writes the channels and the eth0 bus's settings over the eth1 bus that took
    // its place.
    let project = project_of("canvas-plans-moved-bus", TWO_BUSES);
    let buses = drawn(&stopped(&project), "line", "ethercat");
    assert_eq!(buses[0]["projectParams"]["adapter"], json!("eth0"));
    let edited = TWO_BUSES
        .strip_prefix("[[io.drivers]]\nname = \"loopback\"\n\n")
        .expect("the loopback driver comes first");
    project.write("io.toml", edited);

    let reply = add_channels(&project, &buses[0], &["ethercat.slot1.channel0"]);

    assert!(!reply.applied, "{reply:?}");
    let refused = format!("Could not save EtherCAT channels: {CONNECTION_CHANGED}");
    assert_eq!(notice(&reply), Some(("warning", refused.as_str())));
    assert_eq!(read(&project, "io.toml"), edited, "nothing was written");
}

#[test]
fn a_found_subdevices_channels_go_to_the_bus_on_its_adapter() {
    // Specification 25 §5.8. A search found the EL1008 at slot 1 on eth1; its channels go on the
    // project's bus on eth1, which keeps its timeout 300 and stays disabled, and the eth0 bus stays
    // as it was. The SubDevice's identity is not written. A wrong implementation writes the
    // SubDevice's parameters and the channels over the first bus (the eth0 one), or writes its
    // model, slot and vendor into a bus.
    let project = project_of("canvas-plans-found-subdevice", TWO_BUSES);
    let found = json!({
        "adapter": "eth1", "model": "EL1008", "slot": 1, "channels": 8,
        "configured_address": 4097, "alias": 0, "vendor_id": 2, "product_id": 66_076_754,
        "revision": 1_048_576, "serial": 0, "input_bytes": 1, "output_bytes": 0,
    });

    let reply = add_found_channels(&project, &found, &["ethercat.slot1.channel0"]);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        drivers_of(&read(&project, "io.toml")),
        drivers_of(
            "[[io.drivers]]\nname = \"loopback\"\n\n\
             [[io.drivers]]\nname = \"ethercat\"\n\
             params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel1\"] }\n\n\
             [[io.drivers]]\nname = \"ethercat\"\nenabled = false\n\
             params = { adapter = \"eth1\", timeout_ms = 300, selected_channels = [\"ethercat.slot1.channel0\"] }\n"
        )
    );
}

#[test]
fn a_found_subdevice_without_one_bus_on_its_adapter_writes_nothing() {
    // Specification 25 §5.8. Where the project's files configure no bus on the found SubDevice's
    // adapter, or two, or the pane names no adapter, nothing is written and the pane says why. A
    // wrong implementation adds a bus, writes the first bus, or picks one of the two.
    let project = project_of("canvas-plans-no-bus", TWO_BUSES);
    let none = add_found_channels(
        &project,
        &json!({ "adapter": "eth2", "model": "EL1008", "slot": 1 }),
        &["ethercat.slot1.channel0"],
    );
    assert!(!none.applied, "{none:?}");
    assert_eq!(
        notice(&none),
        Some((
            "warning",
            "The project's files configure no EtherCAT bus on the adapter eth2. Add the bus, then \
             choose its channels."
        ))
    );
    assert_eq!(read(&project, "io.toml"), TWO_BUSES, "nothing was written");
    let unnamed = add_found_channels(&project, &json!({}), &["ethercat.slot1.channel0"]);
    assert_eq!(
        notice(&unnamed),
        Some(("warning", plan_texts::ETHERCAT_NOT_CONFIGURED))
    );
    assert_eq!(read(&project, "io.toml"), TWO_BUSES, "nothing was written");

    let two_on_eth0 = TWO_BUSES.replace("adapter = \"eth1\"", "adapter = \"eth0\"");
    let shared = project_of("canvas-plans-shared-adapter", &two_on_eth0);
    let several = add_found_channels(
        &shared,
        &json!({ "adapter": "eth0", "model": "EL1008", "slot": 1 }),
        &["ethercat.slot1.channel0"],
    );
    assert!(!several.applied, "{several:?}");
    assert_eq!(
        notice(&several),
        Some((
            "warning",
            "Several EtherCAT buses of the project use the adapter eth0. Choose the channels from \
             the bus on the canvas."
        ))
    );
    assert_eq!(read(&shared, "io.toml"), two_on_eth0, "nothing was written");
}

#[test]
fn a_connection_of_another_runtime_is_refused() {
    // Specification 25 §5.8. The project's runtime `line` answers at the project's control
    // endpoint, and the runtime `press` of another computer runs the same files: its eth0 bus is
    // `ethercat:1` and its OPC UA server listens on port 4840, as the project's do. Channels and
    // globals chosen in the panes of `press`'s connections are refused with the reason, and the
    // project's files stay as they were. A wrong implementation writes the other runtime's choice
    // into the open project's files: the channels over the project's eth0 bus, or the globals into
    // the project's OPC UA server.
    let project = project_of("canvas-plans-another-runtime", TWO_BUSES);
    let runtime = runtime_with_opcua();
    project.write("runtime.toml", &runtime);
    let buses = configured_params(&project, "ethercat");
    let server = configured_params(&project, "opcua");
    let fleet = fleet_of(json!({
        "primary": answered("unix:///tmp/trust-canvas-plans.sock", "Line",
            report("host:plc-01", "10.0.0.5", "line", "connected", &[])),
        "peers": [answered("tcp://10.0.0.6:9901", "Press",
            report("host:plc-02", "10.0.0.6", "press", "connected", &[
                reported("endpoint:RESOURCE:ethercat:1", "ethercat", buses[0].clone()),
                reported("endpoint:RESOURCE:ethercat:2", "ethercat", buses[1].clone()),
                reported("endpoint:RESOURCE:opcua", "opcua", server[0].clone()),
            ]))],
        "run_mode": "online",
    }));
    let bus = &drawn(&fleet, "press", "ethercat")[0];
    let opcua = &drawn(&fleet, "press", "opcua")[0];
    assert_eq!(bus["project"], json!(false), "{bus:?}");
    assert_eq!(bus["params"]["adapter"], json!("eth0"));

    let channels = add_channels(&project, bus, &["ethercat.slot1.channel0"]);
    let mut args = source_of(opcua);
    args["protocol"] = json!("opcua");
    args["paths"] = json!(["global.Speed"]);
    let globals = act_json(json!({ "op": "expose", "project": project.path, "args": args }));

    for reply in [&channels, &globals] {
        assert!(!reply.applied, "{reply:?}");
        assert_eq!(
            notice(reply),
            Some(("warning", form_texts::CONNECTION_OF_ANOTHER_RUNTIME))
        );
    }
    assert_eq!(read(&project, "io.toml"), TWO_BUSES, "nothing was written");
    assert_eq!(
        read(&project, "runtime.toml"),
        runtime,
        "nothing was written"
    );
}

#[test]
fn expose_writes_the_servers_section_as_the_projects_files_hold_it() {
    // Specification 25 §5.8 and §5.9. The project's files hold the OPC UA server on port 4840
    // publishing Level; the simulator runs the same section on port 4841. Exposing Speed in its
    // pane keeps port 4840 in the project's files and publishes Level and Speed. A project whose
    // files configure no ADS server, exposed through with no connection, asks to configure it. A
    // wrong implementation writes the running runtime's port 4841 over the project's 4840, drops
    // Level, or writes a server that nobody configured.
    let project = TempFolder::new("canvas-plans-expose");
    project.write("runtime.toml", &runtime_with_opcua());
    let mut running = configured_params(&project, "opcua").remove(0);
    running["listen"] = json!("127.0.0.1:4841");
    let fleet = simulated(
        &project,
        &[reported("endpoint:RESOURCE:opcua", "opcua", running)],
    );
    let servers = drawn(&fleet, "Simulator", "opcua");
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert_eq!(servers[0]["params"]["listen"], json!("127.0.0.1:4841"));
    let mut args = source_of(&servers[0]);
    args["protocol"] = json!("opcua");
    args["paths"] = json!(["global.Speed"]);

    let reply = act_json(json!({ "op": "expose", "project": project.path, "args": args }));

    assert!(reply.applied, "{reply:?}");
    let written: toml::Table = read(&project, "runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    let server = &written["runtime"]["opcua"];
    assert_eq!(server["listen"].as_str(), Some("127.0.0.1:4840"));
    assert_eq!(
        server["expose"],
        toml::Value::Array(vec!["Level".into(), "Speed".into()])
    );

    let unconfigured = act_json(json!({
        "op": "expose",
        "project": project.path,
        "args": { "protocol": "ads_server", "paths": ["global.Level"] },
    }));
    assert!(!unconfigured.applied, "{unconfigured:?}");
    assert_eq!(
        notice(&unconfigured),
        Some((
            "warning",
            "Configure the ADS server first, then choose globals to expose."
        ))
    );
}

#[test]
fn expose_of_a_server_that_only_the_running_runtime_reports_starts_from_its_settings() {
    // Specification 25 §5.8. The project's files configure no OPC UA server; the simulator runs one
    // that a deployment from another folder configured, on port 4841 publishing Level. Exposing
    // Speed in its pane writes that server into the project's files with its settings, publishing
    // Level and Speed. A wrong implementation asks to configure the server first, or writes a
    // section without the running server's settings.
    let project = project_of(
        "canvas-plans-runtime-server",
        "[[io.drivers]]\nname = \"loopback\"\n",
    );
    let deployed = TempFolder::new("canvas-plans-deployed");
    deployed.write(
        "runtime.toml",
        &runtime_with_opcua().replace("127.0.0.1:4840", "127.0.0.1:4841"),
    );
    let running = configured_params(&deployed, "opcua").remove(0);
    let fleet = simulated(
        &project,
        &[reported("endpoint:RESOURCE:opcua", "opcua", running)],
    );
    let servers = drawn(&fleet, "Simulator", "opcua");
    assert_eq!(servers.len(), 1, "{servers:?}");
    let mut args = source_of(&servers[0]);
    args["protocol"] = json!("opcua");
    args["paths"] = json!(["global.Speed"]);

    let reply = act_json(json!({ "op": "expose", "project": project.path, "args": args }));

    assert!(reply.applied, "{reply:?}");
    let written: toml::Table = read(&project, "runtime.toml")
        .parse()
        .expect("runtime.toml is TOML");
    let server = &written["runtime"]["opcua"];
    assert_eq!(server["listen"].as_str(), Some("127.0.0.1:4841"));
    assert_eq!(server["allow_anonymous"].as_bool(), Some(true));
    assert_eq!(
        server["expose"],
        toml::Value::Array(vec!["Level".into(), "Speed".into()])
    );
}

#[test]
fn expose_writes_nothing_while_the_projects_files_cannot_be_read() {
    // Specification 25 §5.8. The canvas showed the OPC UA server, which the project's files hold
    // on port 4840 and the simulator runs on port 4841; then a text editor left io.toml broken.
    // Exposing Speed writes nothing, and the pane says why. A wrong implementation, unable to read
    // the files' section, writes the running runtime's port 4841 over the project's 4840.
    let project = project_of(
        "canvas-plans-unreadable",
        "[[io.drivers]]\nname = \"loopback\"\n",
    );
    let runtime = runtime_with_opcua();
    project.write("runtime.toml", &runtime);
    let mut running = configured_params(&project, "opcua").remove(0);
    running["listen"] = json!("127.0.0.1:4841");
    let fleet = simulated(
        &project,
        &[reported("endpoint:RESOURCE:opcua", "opcua", running)],
    );
    let mut args = source_of(&drawn(&fleet, "Simulator", "opcua")[0]);
    args["protocol"] = json!("opcua");
    args["paths"] = json!(["global.Speed"]);
    project.write("io.toml", "[[io.drivers]\nname = \"loopback\"\n");

    let reply = act_json(json!({ "op": "expose", "project": project.path, "args": args }));

    assert!(!reply.applied, "{reply:?}");
    let (tone, text) = notice(&reply).expect("the pane says why");
    assert_eq!(tone, "warning");
    assert!(
        text.starts_with("Could not expose globals: failed to load io.toml:"),
        "{text}"
    );
    assert_eq!(
        read(&project, "runtime.toml"),
        runtime,
        "nothing was written"
    );
}

#[test]
fn expose_keeps_the_stored_login_of_a_server_that_allows_anonymous_access() {
    // Specification 25 §5.8 and specification 11 ("Communication apply mutation and security";
    // checklist G567). The project's OPC UA server allows anonymous access and stores an HMI
    // panel's login; the canvas shows of it only that a login is set. Exposing Speed, with Allow
    // writes ticked, adds Speed after Level and changes nothing else: the OPC UA server has no list
    // of writable globals. A wrong implementation writes the section from what the canvas showed,
    // which deletes the login, or sends `writable`, which the runtime refuses for this server.
    let project = project_with_server("canvas-plans-anonymous-login", OPCUA_SERVER_WITH_LOGIN);
    let before = parsed(&project);

    let reply = expose_on_stopped(&project, "opcua", &["global.Speed"], true);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        notice(&reply),
        Some(("info", "OPC UA server: exposed 1 global. Restart to apply."))
    );
    assert_eq!(
        parsed(&project),
        with_list(before, "opcua", "expose", &["Level", "Speed"])
    );
}

#[test]
fn expose_through_a_server_that_requires_its_login_keeps_the_login() {
    // Specification 25 §5.8 and specification 11 (checklist G567). Only the stored login may use
    // the project's OPC UA server. Exposing Speed adds it after Level and keeps the login. A wrong
    // implementation writes the section from what the canvas showed, which carries no login, and
    // the runtime refuses it: `Enable anonymous access for testing or set username/password.`
    let project = project_with_server("canvas-plans-required-login", OPCUA_SERVER_REQUIRING_LOGIN);
    let before = parsed(&project);

    let reply = expose_on_stopped(&project, "opcua", &["global.Speed"], false);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        parsed(&project),
        with_list(before, "opcua", "expose", &["Level", "Speed"])
    );
}

#[test]
fn expose_through_the_ads_server_keeps_its_client_routes() {
    // Specification 25 §5.8 and specification 11 (checklist G567). The project's ADS server
    // exposes global.TankLevel, none writable, to one client route, and leaves its limits at their
    // defaults. Exposing Setpoint with Allow writes adds Setpoint to both lists, and then exposing
    // Speed without it adds Speed to `expose` only; the route and every other setting stay as
    // stored. A wrong implementation writes the section from what the canvas showed, which writes
    // each default limit into the file, drops the route, leaves Setpoint read-only, makes Speed
    // writable without the user's consent, or replaces global.TankLevel.
    let project = project_with_server("canvas-plans-ads-routes", ADS_SERVER);
    let before = parsed(&project);

    let reply = expose_on_stopped(&project, "ads_server", &["global.Setpoint"], true);

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        notice(&reply),
        Some(("info", "ADS server: exposed 1 global. Restart to apply."))
    );

    let reply = expose_on_stopped(&project, "ads_server", &["global.Speed"], false);

    assert!(reply.applied, "{reply:?}");
    let expected = with_list(
        with_list(
            before,
            "ads_server",
            "expose",
            &["global.TankLevel", "Setpoint", "Speed"],
        ),
        "ads_server",
        "writable",
        &["Setpoint"],
    );
    assert_eq!(parsed(&project), expected);
}

#[test]
fn expose_writes_into_a_stored_server_that_the_canvas_drew_from_the_runtime() {
    // Specification 25 §5.8 and specification 11 (checklist G567). The project's files store the
    // template's OPC UA server: disabled, without anonymous access or a login, exposing nothing,
    // so the canvas does not draw it from them. The simulator runs one that a deployment from
    // another folder configured, on port 4841, with anonymous access. Exposing Speed in that
    // server's pane adds Speed to the stored section, which stays disabled on port 4840 without
    // anonymous access. A wrong implementation takes the section for missing and writes the
    // running server's settings over it, or checks the section as the server's form is checked
    // and refuses it for want of a login.
    let project = project_with_server("canvas-plans-stored-template", TEMPLATE_OPCUA_SERVER);
    let before = parsed(&project);
    let deployed = TempFolder::new("canvas-plans-deployed-elsewhere");
    deployed.write(
        "runtime.toml",
        &runtime_with_opcua().replace("127.0.0.1:4840", "127.0.0.1:4841"),
    );
    let running = configured_params(&deployed, "opcua").remove(0);
    let fleet = simulated(
        &project,
        &[reported("endpoint:RESOURCE:opcua", "opcua", running)],
    );
    let servers = drawn(&fleet, "Simulator", "opcua");
    assert_eq!(servers.len(), 1, "{servers:?}");
    assert_eq!(servers[0]["params"]["listen"], json!("127.0.0.1:4841"));
    assert_eq!(servers[0]["projectParams"], Value::Null, "{servers:?}");
    let mut args = source_of(&servers[0]);
    args["protocol"] = json!("opcua");
    args["paths"] = json!(["global.Speed"]);

    let reply = act_json(json!({ "op": "expose", "project": project.path, "args": args }));

    assert!(reply.applied, "{reply:?}");
    assert_eq!(
        parsed(&project),
        with_list(before, "opcua", "expose", &["Speed"])
    );
}

#[test]
fn a_bus_pane_is_named_by_its_node_or_writes_nothing() {
    // Specification 25 §5.8 and §5.9. A connection that a save on the drawn simulator wrote is
    // named by its instance, `ethercat:2`, and shows the runtime's parameters only: its channels go
    // on that bus. A pane whose node names no instance, or that shows no parameters of its bus,
    // writes nothing and says why. A wrong implementation writes the first bus, or writes a bus
    // without its settings.
    let project = project_of("canvas-plans-named-bus", TWO_BUSES);
    let saved = json!({
        "id": "ethercat:2", "project": true,
        "params": { "adapter": "eth1", "timeout_ms": 300 },
    });
    let reply = add_channels(&project, &saved, &["ethercat.slot2.channel1"]);
    assert!(reply.applied, "{reply:?}");
    let written = read(&project, "io.toml");
    assert_eq!(
        drivers_of(&written),
        drivers_of(
            "[[io.drivers]]\nname = \"loopback\"\n\n\
             [[io.drivers]]\nname = \"ethercat\"\n\
             params = { adapter = \"eth0\", timeout_ms = 250, selected_channels = [\"ethercat.slot1.channel1\"] }\n\n\
             [[io.drivers]]\nname = \"ethercat\"\nenabled = false\n\
             params = { adapter = \"eth1\", timeout_ms = 300, selected_channels = [\"ethercat.slot2.channel1\"] }\n"
        )
    );

    let unnamed = json!({
        "id": "trust-fleet-v1:bus", "project": true,
        "params": { "adapter": "eth0", "timeout_ms": 250 },
    });
    let reply = add_channels(&project, &unnamed, &["ethercat.slot1.channel0"]);
    assert_eq!(
        notice(&reply),
        Some(("warning", form_texts::CONNECTION_NOT_IDENTIFIED))
    );
    let mut unshown = drawn(&stopped(&project), "line", "ethercat").remove(0);
    unshown["params"] = Value::Null;
    unshown["projectParams"] = Value::Null;
    let reply = add_channels(&project, &unshown, &["ethercat.slot1.channel0"]);
    assert_eq!(
        notice(&reply),
        Some(("warning", plan_texts::ETHERCAT_NOT_CONFIGURED))
    );
    assert_eq!(
        read(&project, "io.toml"),
        written,
        "nothing more was written"
    );
}
