//! What a server refuses of one point (specification 11, "OPC UA client worker, cache, and
//! scalar-output integrity"), over a connection to truST's own server.

use std::time::{Duration, Instant};

use ::opcua::types::{NodeId, Variant};

use super::one_byte_nodes::{folder, server, Access};
use super::*;

/// The project's connection has the points `speed`, whose node the server has, `ghost`, whose node it
/// does not have, and `limit`, whose node no client may write. The program gives `speed` 7 and `limit`
/// 8 in one scan. `speed` is written, and each of the others shows the server's status. Catches
/// checklist G935: `ghost` at "connecting" for good, and `speed` faulted by what the server refuses for
/// `limit`.
#[test]
fn a_point_that_the_server_refuses_shows_its_status_and_the_others_go_on() {
    let nodes = ["speed", "ghost", "limit"].map(|name| NodeId::new(1, name));
    let [speed, _, limit] = &nodes;
    let server = server(&[
        (speed, Variant::Int16(1), Access::Writable),
        (limit, Variant::Int16(2), Access::Readable),
    ]);
    let names = ["speed", "ghost", "limit"];
    let access = OpcUaClientPointAccess::ReadWrite;
    let points: Vec<_> = names
        .iter()
        .zip(&nodes)
        .map(|(name, node)| opcua_point(name, &node.to_string(), OpcUaDataType::Int16, access))
        .collect();
    let mut connection = opcua_connection(points.clone());
    connection.endpoint_url.clone_from(&server.endpoint_url);
    connection.timeout_ms = 10_000;
    let mut globals = storage_with_opcua_globals(names.map(|name| (name, Value::Int(0))).to_vec());
    let bindings = opcua_bindings(&globals, &points);
    let client = OpcUaWireClientTransport::new(folder("opcua-refused-nodes"));
    let (mut bridge, worker) =
        OpcUaClientBridge::with_transport(connection, client, bindings).expect("the bridge");
    bridge.program_started(&mut globals);
    let _worker = worker.spawn(Duration::from_millis(5)).expect("the worker");

    let mut scan_until =
        |sets: &[(&str, i16)],
         what: &str,
         done: &dyn Fn(&NamedGlobals, &[OpcUaClientPointStatus]) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let now_ms = opcua_client_now_ms();
                let inputs = bridge.apply_inputs_compiled(&mut globals, now_ms);
                inputs.expect("the inputs");
                for (name, value) in sets {
                    write_global(&mut globals, name, Value::Int(*value));
                }
                let outputs = bridge.capture_outputs_compiled(&mut globals, now_ms);
                outputs.expect("the outputs");
                let statuses = bridge.snapshot().point_statuses;
                if done(&globals, &statuses) {
                    return;
                }
                assert!(Instant::now() < deadline, "no {what}: {statuses:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
    let shows = |statuses: &[OpcUaClientPointStatus], name: &str, why: &str| {
        let status = statuses.iter().find(|status| status.var == name);
        let status = status.expect("the point's status");
        status.state == OpcUaClientConnectionState::Faulted && status.detail == why
    };
    let ghost = format!(
        "The OPC UA server refuses to monitor node '{}': BadNodeIdUnknown",
        nodes[1]
    );
    scan_until(
        &[],
        "values and the status of ghost",
        &|globals, statuses| {
            globals.0["speed"] == Value::Int(1)
                && globals.0["limit"] == Value::Int(2)
                && shows(statuses, "ghost", &ghost)
        },
    );

    let refused = format!(
        "OPC UA client write rejected: OPC UA node '{limit}' write returned BadNotWritable"
    );
    scan_until(
        &[("speed", 7), ("limit", 8)],
        "status of limit",
        &|_, statuses| shows(statuses, "limit", &refused),
    );
    scan_until(&[], "7 at the server", &|globals, statuses| {
        let speed = statuses.iter().find(|status| status.var == "speed");
        let speed = speed.expect("the point's status");
        globals.0["speed"] == Value::Int(7)
            && speed.state == OpcUaClientConnectionState::Connected
            && speed.value == Some(Value::Int(7))
            && shows(statuses, "ghost", &ghost)
    });
}
