//! Specification 11, the OPC UA client points: the nodes of one byte of a server, over a connection.

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use ::opcua::server::prelude::VariableBuilder;
use ::opcua::types::{NodeId, ObjectId, Variant};

use super::*;

/// Whether the clients may write a node of the server.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Access {
    Readable,
    Writable,
}

/// A new folder `name`.
pub(super) fn folder(name: &str) -> PathBuf {
    let folder = trust_test_support::unique_temp_path(name);
    std::fs::create_dir_all(&folder).expect("the folder");
    folder
}

/// truST's server with the nodes `nodes`.
pub(super) fn server(nodes: &[(&NodeId, Variant, Access)]) -> OpcUaWireServer {
    let root = folder("opcua-one-byte-server");
    // The URL of its endpoint names the server's port, so that it cannot listen on port 0.
    for _ in 0..10 {
        // port-retry-ok: when another process takes the port before the server does, the next one is tried.
        let free = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = free.local_addr().expect("its address").to_string();
        drop(free);
        let config = OpcUaRuntimeConfig {
            enabled: true,
            listen: address.into(),
            security: opcua_connection(Vec::new()).security,
            ..OpcUaRuntimeConfig::default()
        };
        let quiet = Box::new(|_| {});
        match start_wire_server("plant", &config, Arc::new(|| None), Some(&root), quiet) {
            Ok(server) => {
                let server = server.expect("the server is enabled");
                let space = server.server.read().address_space();
                let mut space = space.write();
                for (id, value, access) in nodes {
                    let node = VariableBuilder::new(id, id.to_string(), id.to_string());
                    let node = node.data_type(value.scalar_data_type().expect("a scalar"));
                    let mut node = node.value(value.clone());
                    if *access == Access::Writable {
                        node = node.writable();
                    }
                    assert!(node
                        .organized_by(ObjectId::ObjectsFolder)
                        .insert(&mut space));
                }
                drop(space);
                return server;
            }
            Err(error) if error.to_string().contains("is unavailable") => {}
            Err(error) => panic!("the server starts: {error}"),
        }
    }
    panic!("another process took each port before the server did");
}

/// A `sint` point exchanges a node of the type SByte and a `usint` point one of the type Byte, each over its whole
/// range. An `int` point reads such a node too, and the server refuses what it writes: a node takes values of its own
/// type alone. The node browser offers each node with the type that it can also be written with. Catches a client that
/// knows no such node, one that sends it a value of two bytes, and a point chosen in the browser whose writes the server
/// refuses.
#[test]
fn a_node_of_one_byte_is_read_and_written_as_its_own_type() {
    let (offset, mask) = (NodeId::new(1, "offset"), NodeId::new(1, "mask"));
    let server = server(&[
        (&offset, Variant::SByte(-128), Access::Writable),
        (&mask, Variant::Byte(255), Access::Writable),
    ]);
    let mut connection = opcua_connection(Vec::new());
    connection.endpoint_url.clone_from(&server.endpoint_url);
    let pki = folder("opcua-one-byte-client");
    let point = |node: &NodeId, data_type| {
        let access = OpcUaClientPointAccess::ReadWrite;
        opcua_point("value", &node.to_string(), data_type, access)
    };
    let read = |point: &OpcUaClientPointConfig| {
        let values = read_opcua_client_point_values(&pki, &connection, std::slice::from_ref(point));
        let values = values.expect("the client reads the node");
        values.into_iter().next().expect("one value").1
    };
    let write = |point: &OpcUaClientPointConfig, value: Value| {
        write_opcua_client_point_values(&pki, &connection, &[(point.clone(), value)])
    };

    let (sint, usint) = (OpcUaDataType::SByte, OpcUaDataType::Byte);
    for (node, data_type, held, sent, then) in [
        (
            &offset,
            sint,
            Value::SInt(-128),
            Value::SInt(127),
            Value::SInt(127),
        ),
        (
            &mask,
            usint,
            Value::USInt(255),
            Value::Byte(0x0F),
            Value::USInt(15),
        ),
    ] {
        let point = point(node, data_type);
        assert_eq!(read(&point), held);
        write(&point, sent).expect("the server takes a value of the node's type");
        assert_eq!(read(&point), then);
    }

    let wider = point(&offset, OpcUaDataType::Int16);
    assert_eq!(read(&wider), Value::Int(127));
    let refused = write(&wider, Value::Int(1)).expect_err("a value of two bytes");
    assert!(refused.to_string().contains("BadTypeMismatch"), "{refused}");
    assert_eq!(read(&wider), Value::Int(127));

    let (url, auth) = (&connection.endpoint_url, connection.auth.clone());
    let found = browse_opcua_client_nodes(&pki, url, connection.security, auth, true, 1, 64);
    let found = found.expect("the server's nodes").nodes;
    for (node, offered) in [(&offset, "sbyte"), (&mask, "byte")] {
        let node = found.iter().find(|found| found.id == node.to_string());
        let node = node.expect("the node is found");
        assert_eq!((node.data_type.as_str(), node.writable), (offered, true));
        assert!(parse_opcua_client_data_type(&node.data_type).is_ok());
    }
}

/// The client that a running program keeps connected takes the values of both nodes from its subscription and
/// writes them, a `BYTE` as a Byte. Catches a client whose one-shot reads and writes know a node of one byte while the
/// connection of a project does not.
#[test]
fn a_connection_of_a_project_exchanges_nodes_of_one_byte() {
    let (offset, mask) = (NodeId::new(1, "offset"), NodeId::new(1, "mask"));
    let server = server(&[
        (&offset, Variant::SByte(-128), Access::Writable),
        (&mask, Variant::Byte(255), Access::Writable),
    ]);
    let point = |var: &str, node: &NodeId, data_type| {
        let access = OpcUaClientPointAccess::ReadWrite;
        opcua_point(var, &node.to_string(), data_type, access)
    };
    let points = [
        point("offset", &offset, OpcUaDataType::SByte),
        point("mask", &mask, OpcUaDataType::Byte),
    ];
    let mut connection = opcua_connection(points.to_vec());
    connection.endpoint_url.clone_from(&server.endpoint_url);
    connection.timeout_ms = 10_000;

    let mut client = OpcUaWireClientTransport::new(folder("opcua-one-byte-connection"));
    let sink = OpcUaClientEventSink::new(1, &points);
    client
        .connect(&connection, sink.clone())
        .expect("the client connects");
    client
        .subscribe_read_points(&points, sink.clone())
        .expect("the client subscribes");
    let mut held = BTreeMap::new();
    let mut until = |offset: Value, mask: Value| {
        let expected = BTreeMap::from([("offset".into(), offset), ("mask".into(), mask)]);
        let deadline = Instant::now() + Duration::from_secs(10);
        while held != expected {
            assert!(
                Instant::now() < deadline,
                "{held:?} instead of {expected:?}"
            );
            for (_, event) in sink.drain() {
                if let OpcUaClientWorkerEvent::Sample { sample, .. } = event {
                    let value = sample.value.unwrap_or_else(|| panic!("{}", sample.detail));
                    held.insert(sample.var.to_string(), value);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    until(Value::SInt(-128), Value::USInt(255));
    let [offset, mask] = points;
    let answers = client
        .write_values(&[(offset, Value::SInt(1)), (mask, Value::Byte(2))])
        .expect("the server answers");
    assert_eq!(answers, [Ok(()), Ok(())], "values of the nodes' types");
    until(Value::SInt(1), Value::USInt(2));
}

/// Looking up the first matching node would give both callbacks to the SINT and leave the INT
/// without its own reading of the same SByte.
#[test]
fn two_points_on_one_node_each_get_their_own_report() {
    let offset = NodeId::new(1, "offset");
    let server = server(&[(&offset, Variant::SByte(-7), Access::Readable)]);
    let access = OpcUaClientPointAccess::Read;
    let points = [
        opcua_point("a", &offset.to_string(), OpcUaDataType::SByte, access),
        opcua_point("b", &offset.to_string(), OpcUaDataType::Int16, access),
    ];
    let mut connection = opcua_connection(points.to_vec());
    connection.endpoint_url.clone_from(&server.endpoint_url);
    connection.timeout_ms = 10_000;
    let shared = OpcUaSharedClientCache::new(&points);
    let client = OpcUaWireClientTransport::new(folder("opcua-shared-node"));
    let mut worker = OpcUaClientWorker::new(connection, client, shared.clone());
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        worker.tick(opcua_client_now_ms()).expect("client tick");
        let snapshot = shared.snapshot();
        if snapshot.values.len() == 2 {
            assert_eq!(snapshot.values["a"], Value::SInt(-7));
            assert_eq!(snapshot.values["b"], Value::Int(-7));
            break;
        }
        assert!(Instant::now() < deadline, "{snapshot:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
