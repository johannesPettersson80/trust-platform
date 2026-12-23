//! Two runtimes of the canvas that exchange values (specification 25 §5.7): each reports the address that it
//! talks to, and the line leads to the other one's card.

use serde_json::{json, Value};

use super::fixtures::{answered, endpoint, runtime};
use crate::topology::{self, RuntimeReport, Topology, TopologyInputs};

const LINE: &str = "192.168.10.20";
const OTHER: &str = "192.168.10.30";

/// An endpoint of the runtime `owner`, as its report gives it.
fn end(owner: &str, protocol: &str, address: &str, params: Value) -> Value {
    let mut end = json!({
        "id": format!("endpoint:{owner}:{protocol}"), "kind": "service", "protocol": protocol,
        "name": protocol, "address": address, "health": "connected", "detail": "", "owned": true,
        "supports_test": false,
    });
    end["params"] = params;
    end
}

/// What the runtime `name` answers at `port` of the computer `ip`: itself, and the addresses that `lines`
/// say it talks to, each as the protocol, the far end's identity, its name and the detail of the line.
fn answers(name: &str, ip: &str, port: u16, ends: &[Value], lines: &[[&str; 4]]) -> RuntimeReport {
    let external: Vec<Value> = lines
        .iter()
        .map(|[protocol, id, called, _]| {
            json!({ "id": id, "kind": "server", "name": called, "via_protocol": [protocol],
                "direction": "outbound" })
        })
        .collect();
    let wires: Vec<Value> = lines
        .iter()
        .map(|[protocol, id, _, detail]| {
            json!({ "from": format!("endpoint:{name}:{protocol}"), "to": id, "protocol": protocol,
                "direction": "outbound", "same_host": false, "status": "connected", "secure": true,
                "detail": detail })
        })
        .collect();
    let endpoint = format!("tcp://{ip}:{port}");
    let report = json!({
        "schema_version": 3, "links": wires, "shared": [], "external": external,
        "hosts": [{
            "host_id": format!("host:{ip}"), "hostname": format!("pc-{}", &ip[11..]), "arch": "x86_64",
            "os": "linux", "ips": [ip], "containers": [],
            "runtimes": [{
                "runtime_id": name, "name": name, "control_endpoint": endpoint, "mode": "online",
                "cycle_ms": 10, "health": "connected", "detail": "", "endpoints": ends,
            }],
        }],
    });
    answered(&endpoint, report)
}

/// The runtime `name` with an OPC UA client that reads from `url`.
fn reads(name: &str, ip: &str, port: u16, url: &str) -> RuntimeReport {
    let params = json!({ "connections": [{ "name": "Values", "endpoint_url": url }] });
    let far = format!("external:opcua:{url}");
    let line = ["opcua_client", far.as_str(), "OPC UA server Values", url];
    answers(
        name,
        ip,
        port,
        &[end(name, "opcua_client", url, params)],
        &[line],
    )
}

/// The runtime `name` with an OPC UA server that listens at `listen`.
fn serves(name: &str, ip: &str, port: u16, listen: &str) -> RuntimeReport {
    answers(
        name,
        ip,
        port,
        &[end(name, "opcua", listen, json!({ "enabled": true }))],
        &[],
    )
}

fn merged(peers: Vec<RuntimeReport>) -> Topology {
    topology::merge(&TopologyInputs {
        peers,
        ..TopologyInputs::default()
    })
}

/// Whether the only line leads from the `client` of Filling to the `server` of Packing, and nothing else
/// stands at its end.
fn is_joined(topology: &Topology, client: &str, server: &str) -> bool {
    let [link] = topology.links.as_slice() else {
        panic!("one line: {:?}", topology.links);
    };
    link.from == endpoint(runtime(topology, "Filling"), client).id
        && link.to == endpoint(runtime(topology, "Packing"), server).id
        && topology.external.is_empty()
}

/// The address of the other computer and the port of its server make it the runtime that stands there.
/// Catches a second card for a runtime that the user sees already, beside a wrong port or a wrong computer
/// that is taken for it.
#[test]
fn a_connection_to_the_server_of_another_runtime_leads_to_that_runtime() {
    let packing = || serves("Packing", OTHER, 9901, "0.0.0.0:4840");
    for url in [
        "opc.tcp://192.168.10.30:4840",
        "opc.tcp://192.168.10.30:4840/plc/",
        "opc.tcp://pc-30:4840",
        "opc.tcp://PC-30.local:4840",
    ] {
        let topology = merged(vec![reads("Filling", LINE, 9901, url), packing()]);
        assert!(is_joined(&topology, "opcua_client", "opcua"), "{url}");
    }
    for url in [
        "opc.tcp://192.168.10.30:4841",
        "opc.tcp://192.168.10.31:4840",
        "opc.tcp://127.0.0.1:4840",
    ] {
        let topology = merged(vec![reads("Filling", LINE, 9901, url), packing()]);
        assert!(!is_joined(&topology, "opcua_client", "opcua"), "{url}");
        assert_eq!(topology.external.len(), 1, "{url} has a card of its own");
    }
}

/// `127.0.0.1` is the other runtime of the same computer. Catches one computer whose two runtimes look
/// unconnected.
#[test]
fn this_computers_own_address_leads_to_a_runtime_beside_it() {
    let topology = merged(vec![
        reads("Filling", LINE, 9901, "opc.tcp://127.0.0.1:4840"),
        serves("Packing", LINE, 9902, "127.0.0.1:4840"),
    ]);
    assert!(is_joined(&topology, "opcua_client", "opcua"));
}

/// Two runtimes of a computer with the same port in their settings: only one of them can answer, and the
/// canvas does not know which. Catches a line to the wrong one.
#[test]
fn two_that_would_serve_at_one_place_get_no_line() {
    let topology = merged(vec![
        reads("Filling", LINE, 9901, "opc.tcp://192.168.10.30:4840"),
        serves("Packing", OTHER, 9901, "0.0.0.0:4840"),
        serves("Capping", OTHER, 9902, "0.0.0.0:4840"),
    ]);
    assert!(!is_joined(&topology, "opcua_client", "opcua"));
    assert_eq!(topology.external.len(), 1);
}

/// The other protocols that two runtimes can talk: the mesh, which names its partners by address, the
/// program's own TCP connections, which are reported without a line, and ADS, which goes by the Net ID.
/// Catches a partner that is found for OPC UA only.
#[test]
fn every_protocol_between_two_runtimes_leads_to_the_other_one() {
    let mesh = |name: &str| end(name, "mesh", "0.0.0.0:5200", json!({}));
    let partner = ["mesh", "external:mesh:0", "192.168.10.30:5200", ""];
    let topology = merged(vec![
        answers("Filling", LINE, 9901, &[mesh("Filling")], &[partner]),
        answers("Packing", OTHER, 9901, &[mesh("Packing")], &[]),
    ]);
    assert!(is_joined(&topology, "mesh", "mesh"));

    let client = end("Filling", "tcp", "192.168.10.30:9100", json!({}));
    let server = end("Packing", "tcp_server", "0.0.0.0:9100", json!({}));
    let topology = merged(vec![
        answers("Filling", LINE, 9901, &[client], &[]),
        answers("Packing", OTHER, 9901, &[server], &[]),
    ]);
    assert!(is_joined(&topology, "tcp", "tcp_server"));

    let route = json!({ "connections": [{ "name": "Packing", "target_net_id": "5.1.2.3.1.1" }] });
    let client = end("Filling", "ads", "", route);
    let server = end(
        "Packing",
        "ads_server",
        "0.0.0.0:48898",
        json!({ "ams_net_id": "5.1.2.3.1.1" }),
    );
    let far = ["ads", "external:ads:5.1.2.3.1.1", "TwinCAT", ""];
    let topology = merged(vec![
        answers("Filling", LINE, 9901, &[client], &[far]),
        answers("Packing", OTHER, 9901, &[server], &[]),
    ]);
    assert!(is_joined(&topology, "ads", "ads_server"));
}

/// A runtime that talks to itself keeps the card of the server, because no line can show it. Catches a
/// connection that is nowhere on the canvas.
#[test]
fn a_runtimes_connection_to_itself_keeps_its_card() {
    let url = "opc.tcp://192.168.10.20:4840";
    let params = json!({ "connections": [{ "name": "Values", "endpoint_url": url }] });
    let ends = [
        end("Filling", "opcua_client", url, params),
        end(
            "Filling",
            "opcua",
            "0.0.0.0:4840",
            json!({ "enabled": true }),
        ),
    ];
    let far = format!("external:opcua:{url}");
    let line = ["opcua_client", far.as_str(), "OPC UA server Values", url];
    let topology = merged(vec![answers("Filling", LINE, 9901, &ends, &[line])]);
    assert_eq!(topology.external.len(), 1);
}
