//! The canvas's browse panes send the browse that Rust names (specification 25 §5.8 and §5.15;
//! checklist G566): an `EtherCAT` bus's pane names the bus's `io.toml` instance and no target, the
//! pane of a `SubDevice` that a search found names the bus of the project's files on its adapter,
//! the pane of an OPC UA or ADS client connection sends only what a browse reads of its one
//! connection (checklist G575), and every other pane sends the target that it opened with, each
//! with the connection that the target names. Every expected value is written out from the
//! project's files below, and each `EtherCAT` and OPC UA request is run through the runtime's own
//! browse.

use serde_json::{json, Value};

use super::plans_tests::{configured_params, drawn, project_of, reported, source_of, stopped};
use super::tests::{act_json, answered, fleet_of, report};
use crate::test_project::{runtime_toml, TempFolder};
use crate::texts::forms as form_texts;

/// A loopback driver, then the packing line's bus on `eth0` with an 8-channel EL1008 in slot 1,
/// then the palletizer's bus on `eth1` with a 4-channel EL2004 in slot 3.
const TWO_BUSES: &str = "[[io.drivers]]\nname = \"loopback\"\n\n\
    [[io.drivers]]\nname = \"ethercat\"\nparams = { adapter = \"eth0\", timeout_ms = 250, \
    modules = [{ model = \"EL1008\", slot = 1, channels = 8 }] }\n\n\
    [[io.drivers]]\nname = \"ethercat\"\nparams = { adapter = \"eth1\", timeout_ms = 300, \
    modules = [{ model = \"EL2004\", slot = 3, channels = 4 }] }\n";

/// The title of a failed `EtherCAT` browse (specification 25 §5.8).
const ETHERCAT_BROWSE_FAILED: &str = "EtherCAT browse failed";

/// The arguments of the pane of `protocol` and `kind` that opened with `target` and came from the
/// connection `source` (`Value::Null` for the pane of a found device).
fn pane(protocol: &str, kind: &str, target: Value, source: Value) -> Value {
    let mut args = if source.is_object() {
        source
    } else {
        json!({})
    };
    args["protocol"] = json!(protocol);
    args["kind"] = json!(kind);
    args["target"] = target;
    args
}

/// The answer of `browse_request` for the pane `args` while `project` is the open project's
/// folder, or while no project folder is open.
fn browse_request(project: Option<&TempFolder>, args: Value) -> Value {
    let mut request = json!({ "op": "browse_request" });
    request["args"] = args;
    if let Some(project) = project {
        request["project"] = json!(project.path);
    }
    act_json(request).result.expect("browse_request answers")
}

/// The pane of the `SubDevice` EL2004 in slot 3 that a search found on `adapter`.
fn found_on(adapter: Option<&str>) -> Value {
    let mut subdevice = json!({ "model": "EL2004", "slot": 3, "channels": 4 });
    if let Some(adapter) = adapter {
        subdevice["adapter"] = json!(adapter);
    }
    pane("ethercat", "channels", subdevice, Value::Null)
}

/// The modules that the runtime's browse lists for `request` in the files of `project`: each
/// module's name and its number of channels.
fn listed(project: &TempFolder, request: &Value) -> Vec<(String, usize)> {
    let answer = trust_runtime::control::offline_comm_browse_symbols_project_json(
        &project.path,
        request.clone(),
    )
    .expect("the runtime browses the request");
    answer["tree"]
        .as_array()
        .expect("a tree")
        .iter()
        .map(|module| {
            (
                module["name"].as_str().unwrap_or_default().to_owned(),
                module["children"].as_array().map_or(0, Vec::len),
            )
        })
        .collect()
}

/// The connection of `protocol` on `adapter` among `connections`.
fn on_adapter<'a>(connections: &'a [Value], adapter: &str) -> &'a Value {
    connections
        .iter()
        .find(|connection| connection["params"]["adapter"] == json!(adapter))
        .expect("a bus on the adapter")
}

/// The pane's error of `answer`: its title and what it says, with no request.
fn refusal(answer: &Value) -> (&str, &str) {
    assert_eq!(answer.get("request"), None, "{answer}");
    (
        answer["error"]["title"].as_str().unwrap_or_default(),
        answer["error"]["detail"].as_str().unwrap_or_default(),
    )
}

#[test]
fn a_buses_browse_names_its_instance_and_lists_its_modules() {
    // Specification 25 §5.8: `Browse channels` of a bus names the bus's `io.toml` instance
    // (`{protocol}:{index}`) and no target, and lists the modules that the files configure for
    // that bus. The palletizer's bus is the third driver of io.toml, `ethercat:2`. A wrong
    // implementation sends the bus's settings as the target, which the runtime refuses (`unknown
    // field adapter`, checklist G566), or names no bus, so that the runtime lists the packing
    // line's EL1008.
    let project = project_of("canvas-browse-bus", TWO_BUSES);
    let buses = drawn(&stopped(&project), "line", "ethercat");
    let palletizer = on_adapter(&buses, "eth1");

    let answer = browse_request(
        Some(&project),
        pane(
            "ethercat",
            "channels",
            palletizer["params"].clone(),
            source_of(palletizer),
        ),
    );

    assert_eq!(
        answer,
        json!({ "request": {
            "protocol": "ethercat",
            "kind": "channels",
            "instance_id": "ethercat:2",
        } })
    );
    assert_eq!(
        listed(&project, &answer["request"]),
        [("EL2004 (slot 3)".to_owned(), 4)]
    );
}

#[test]
fn a_found_subdevices_browse_names_the_bus_on_its_adapter() {
    // Specification 25 §5.8: the pane of a SubDevice that a search found lists the bus of the
    // project's files on that SubDevice's adapter, the bus that its `Add channels` writes. A wrong
    // implementation sends the found SubDevice's identity as the target, which the runtime refuses,
    // or names no bus, so that the runtime lists the first bus's EL1008.
    let project = project_of("canvas-browse-found", TWO_BUSES);

    let answer = browse_request(Some(&project), found_on(Some("eth1")));

    assert_eq!(
        answer,
        json!({ "request": {
            "protocol": "ethercat",
            "kind": "channels",
            "instance_id": "ethercat:2",
        } })
    );
    assert_eq!(
        listed(&project, &answer["request"]),
        [("EL2004 (slot 3)".to_owned(), 4)]
    );
}

#[test]
fn a_pane_without_one_bus_of_the_open_project_lists_nothing_and_says_why() {
    // Specification 25 §5.8: where an EtherCAT pane has no bus of the open project to list, it
    // lists nothing and says why under the title of a failed EtherCAT browse: in the words of
    // `Add channels` for a node that names no io.toml instance, for a bus or SubDevice without
    // settings or adapter, and for an adapter on which the files configure no bus, or several;
    // with the reason when no project folder is open or the files cannot be read. A wrong
    // implementation sends a request that names no bus, for which the runtime lists the first
    // bus, or titles the failure as an OPC UA browse.
    let shared_adapter = TWO_BUSES.replace("eth1", "eth0");
    let not_configured = "Configure EtherCAT modules first, then browse channels.";
    for (case, io, args, said) in [
        (
            "no bus on the SubDevice's adapter",
            TWO_BUSES,
            found_on(Some("eth9")),
            "The project's files configure no EtherCAT bus on the adapter eth9. Add the bus, \
             then choose its channels.",
        ),
        (
            "several buses on the SubDevice's adapter",
            shared_adapter.as_str(),
            found_on(Some("eth0")),
            "Several EtherCAT buses of the project use the adapter eth0. Choose the channels from \
             the bus on the canvas.",
        ),
        (
            "a SubDevice without an adapter",
            TWO_BUSES,
            found_on(None),
            not_configured,
        ),
        (
            "a node that names no io.toml instance",
            TWO_BUSES,
            pane(
                "ethercat",
                "channels",
                json!({ "adapter": "eth1" }),
                json!({
                    "connection": "bus-without-identity",
                    "project": true,
                    "expected_params": { "adapter": "eth1" },
                }),
            ),
            "This connection could not be identified. Refresh Devices & Connections and try \
             again.",
        ),
        (
            "a bus without settings",
            TWO_BUSES,
            pane(
                "ethercat",
                "channels",
                json!({}),
                json!({ "connection": "ethercat:2", "project": true }),
            ),
            not_configured,
        ),
    ] {
        let project = project_of("canvas-browse-no-bus", io);

        let answer = browse_request(Some(&project), args);

        assert_eq!(refusal(&answer), (ETHERCAT_BROWSE_FAILED, said), "{case}");
    }

    let answer = browse_request(None, found_on(Some("eth1")));
    assert_eq!(
        refusal(&answer),
        (
            ETHERCAT_BROWSE_FAILED,
            "The panel has no project folder to browse."
        ),
        "no project folder is open"
    );

    let unreadable = project_of("canvas-browse-unreadable", TWO_BUSES);
    unreadable.write("runtime.toml", "[resource\n");
    let answer = browse_request(Some(&unreadable), found_on(Some("eth1")));
    let (title, said) = refusal(&answer);
    assert_eq!(title, ETHERCAT_BROWSE_FAILED);
    assert!(
        said.contains("runtime.toml"),
        "the reason names the file that cannot be read: {said}"
    );
}

#[test]
fn a_bus_of_another_runtime_lists_nothing_and_says_why() {
    // Specification 25 §5.8: a bus of another runtime than the open project's own is not
    // browsed, and the pane says why in the words of `Add channels`. The runtime `press` of
    // another computer runs the same files, so its palletizer's bus is `ethercat:2`, as the
    // project's is. A wrong implementation lists the open project's bus at the same position.
    let project = project_of("canvas-browse-another-runtime", TWO_BUSES);
    let buses = configured_params(&project, "ethercat");
    let fleet = fleet_of(json!({
        "primary": answered("unix:///tmp/trust-canvas-browse.sock", "Line",
            report("host:plc-01", "10.0.0.5", "line", "connected", &[])),
        "peers": [answered("tcp://10.0.0.6:9901", "Press",
            report("host:plc-02", "10.0.0.6", "press", "connected", &[
                reported("endpoint:RESOURCE:ethercat:1", "ethercat", buses[0].clone()),
                reported("endpoint:RESOURCE:ethercat:2", "ethercat", buses[1].clone()),
            ]))],
        "run_mode": "online",
    }));
    let press_buses = drawn(&fleet, "press", "ethercat");
    let palletizer = on_adapter(&press_buses, "eth1");
    assert_eq!(palletizer["project"], json!(false), "{palletizer}");

    let answer = browse_request(
        Some(&project),
        pane(
            "ethercat",
            "channels",
            palletizer["params"].clone(),
            source_of(palletizer),
        ),
    );

    assert_eq!(
        refusal(&answer),
        (
            ETHERCAT_BROWSE_FAILED,
            form_texts::CONNECTION_OF_ANOTHER_RUNTIME
        )
    );
}

#[test]
fn every_other_pane_sends_what_its_browse_reads_and_the_connection_that_it_names() {
    // Specification 25 §5.4 and §5.15: every pane but an EtherCAT pane sends, when it opened with
    // a target, the fields of it that a browse reads: for an OPC UA client its endpoint, security
    // and name with the pane's trust flag, here set, and without its poll interval; for an ADS
    // client its host as `ip`, its AMS net id, its name and its ADS port, here 301 and 851 for a
    // target that names none, and not the ports that the pane shows; for a local picker the target
    // as it is. Each names the connection that the target names. A wrong implementation drops or
    // rewrites what a browse reads (the trust flag, the port), sends a field that the runtime
    // refuses, sends an empty target, names a connection for a target without a name, or loses
    // the name of the connection.
    let project = project_of("canvas-browse-others", TWO_BUSES);
    let client = json!({
        "endpoint_url": "opc.tcp://10.0.0.7:4840",
        "security_policy": "none",
        "name": "Filler",
        "trust_server_certificate": true,
        "poll_interval_ms": 250,
    });
    let plc = json!({
        "host": "10.0.0.8",
        "ams_net_id": "5.23.91.12.1.1",
        "name": "Press",
        "ams_port": 301,
        "responding_ads_ports": [301, 851],
    });
    let unnamed = json!({ "host": "10.0.0.8", "name": "" });
    for (protocol, kind, target, expected) in [
        (
            "opcua_client",
            "nodes",
            client,
            json!({
                "protocol": "opcua_client",
                "kind": "nodes",
                "target": {
                    "endpoint_url": "opc.tcp://10.0.0.7:4840",
                    "security_policy": "none",
                    "name": "Filler",
                    "trust_server_certificate": true,
                },
                "connection_name": "Filler",
            }),
        ),
        (
            "ads",
            "symbols",
            plc,
            json!({
                "protocol": "ads",
                "kind": "symbols",
                "target": {
                    "ip": "10.0.0.8",
                    "ams_net_id": "5.23.91.12.1.1",
                    "name": "Press",
                    "ams_port": 301,
                },
                "connection_name": "Press",
            }),
        ),
        (
            "ads",
            "symbols",
            unnamed,
            json!({
                "protocol": "ads",
                "kind": "symbols",
                "target": { "ip": "10.0.0.8", "ams_port": 851 },
            }),
        ),
        (
            "opcua",
            "symbols",
            json!({ "local": true }),
            json!({ "protocol": "opcua", "kind": "symbols", "target": { "local": true } }),
        ),
        (
            "ads",
            "symbols",
            json!({}),
            json!({ "protocol": "ads", "kind": "symbols" }),
        ),
    ] {
        let answer = browse_request(Some(&project), pane(protocol, kind, target, Value::Null));

        assert_eq!(
            answer,
            json!({ "request": expected }),
            "{protocol} {expected}"
        );
    }
}

/// The client sections of `runtime.toml`: the OPC UA client's connections in `opcua_client.toml`
/// and the ADS client's in `ads.toml`.
const CLIENT_SECTIONS: &str = "[runtime.opcua_client]\nenabled = true\n\
    config_path = \"opcua_client.toml\"\n\n[runtime.ads]\nenabled = true\nconfig_path = \"ads.toml\"\n";

/// The OPC UA client's file: `Filler`, at a loopback port where no server listens, reads a level
/// every 250 ms.
const OPCUA_CLIENT_FILE: &str = "[[connections]]\nname = \"Filler\"\n\
    endpoint_url = \"opc.tcp://127.0.0.1:1\"\nsecurity_policy = \"none\"\n\
    security_mode = \"none\"\nauth = \"anonymous\"\ntrust_server_certificate = false\n\
    poll_interval_ms = 250\ntimeout_ms = 1000\n\n\
    [[connections.points]]\nvar = \"Level\"\nnode_id = \"ns=2;s=Level\"\ntype = \"REAL\"\n\
    access = \"read\"\n";

/// The ADS client's file: `Press`, the PLC at 10.0.0.8 on port 851, with one imported tag.
const ADS_CLIENT_FILE: &str = "[[connections]]\nname = \"Press\"\n\
    target_net_id = \"5.23.91.12.1.1\"\nhost = \"10.0.0.8\"\nams_port = 851\n\n\
    [[connections.points]]\nvar = \"press_count\"\nsymbol = \"MAIN.nCount\"\ntype = \"DINT\"\n";

#[test]
fn a_configured_client_connection_is_browsed_with_only_what_its_browse_reads() {
    // Specification 25 §5.4 ("ADS and OPC UA browse each receive one configured client
    // connection") and §5.15; specification 11 ("Unknown request or target keys reject"). The
    // canvas opens the pane of a configured client connection with the connection as the topology
    // reports it, and for ADS with the device's imported tags, ports and connections, which the
    // pane shows. Its browse sends only what the runtime reads: for `Filler` its endpoint,
    // security, login kind and name, with its trust flag; for `Press` its host as `ip`, its AMS
    // net id, its name and its port 851. Run through the runtime's own browse, Filler's request
    // reaches the endpoint, where no server listens (`endpoint_unreachable`). A wrong
    // implementation sends the pane's target as it is, which the runtime refuses as a payload
    // (``unknown field `username_set` ``, ``unknown field `local_net_id_set` ``), so the browse
    // lists nothing (checklist G575).
    let project = TempFolder::new("canvas-browse-clients");
    project.write("io.toml", "[[io.drivers]]\nname = \"loopback\"\n");
    project.write(
        "runtime.toml",
        &format!(
            "{}\n{CLIENT_SECTIONS}",
            runtime_toml("line", "unix:///tmp/trust-canvas-browse-clients.sock", None)
        ),
    );
    project.write("opcua_client.toml", OPCUA_CLIENT_FILE);
    project.write("ads.toml", ADS_CLIENT_FILE);
    let canvas = stopped(&project);
    let filler = &drawn(&canvas, "line", "opcua_client")[0];
    let press = &drawn(&canvas, "line", "ads")[0];

    let filler_browse = browse_request(
        Some(&project),
        pane(
            "opcua_client",
            "nodes",
            filler["browseTarget"].clone(),
            source_of(filler),
        ),
    );
    let press_browse = browse_request(
        Some(&project),
        pane(
            "ads",
            "symbols",
            press["browseTarget"].clone(),
            source_of(press),
        ),
    );

    assert_eq!(
        filler_browse,
        json!({ "request": {
            "protocol": "opcua_client",
            "kind": "nodes",
            "target": {
                "endpoint_url": "opc.tcp://127.0.0.1:1",
                "security_policy": "none",
                "security_mode": "none",
                "auth": "anonymous",
                "name": "Filler",
                "trust_server_certificate": false,
            },
            "connection_name": "Filler",
        } })
    );
    assert_eq!(
        press_browse,
        json!({ "request": {
            "protocol": "ads",
            "kind": "symbols",
            "target": {
                "ip": "10.0.0.8",
                "ams_net_id": "5.23.91.12.1.1",
                "name": "Press",
                "ams_port": 851,
            },
            "connection_name": "Press",
        } })
    );
    let answer = trust_runtime::control::offline_comm_browse_symbols_project_json(
        &project.path,
        filler_browse["request"].clone(),
    )
    .expect("the runtime takes the request");
    assert_eq!(
        answer["error"]["code"],
        json!("endpoint_unreachable"),
        "{answer}"
    );
}

#[test]
fn a_failed_browse_is_titled_with_what_was_browsed() {
    // Specification 25 §5.8: a failed browse that the runtime does not classify is titled with
    // what was browsed, with the runtime's message as what it says. A wrong implementation titles
    // every such failure as the browse of an OPC UA client connection (checklist G566), or drops
    // the message.
    for (protocol, title) in [
        ("ethercat", "EtherCAT browse failed"),
        ("opcua", "OPC UA server browse failed"),
        ("ads_server", "ADS server browse failed"),
        ("opcua_client", "OPC UA browse failed"),
    ] {
        let view = act_json(json!({
            "op": "browse_error",
            "args": { "protocol": protocol, "error": { "message": "The device did not answer." } },
        }))
        .result
        .expect("browse_error answers");

        assert_eq!(
            (view["title"].as_str(), view["detail"].as_str()),
            (Some(title), Some("The device did not answer.")),
            "{protocol}"
        );
    }
}
