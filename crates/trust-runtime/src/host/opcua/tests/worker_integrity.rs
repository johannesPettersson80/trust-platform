use super::*;

/// Each refused subscription stays faulted until the node is monitored. Sending refusals through
/// the 256 slots for callbacks loses the last one, and a successful write must not hide it either.
#[test]
fn all_refused_nodes_stay_faulted_even_after_a_write() {
    let points: Vec<_> = (1..=257)
        .map(|index| {
            opcua_point(
                &format!("point{index}"),
                &format!("ns=2;i={index}"),
                OpcUaDataType::Int16,
                OpcUaClientPointAccess::ReadWrite,
            )
        })
        .collect();
    let shared = OpcUaSharedClientCache::new(&points);
    let mut server = MockOpcUaClientTransport::default();
    for point in &points {
        server
            .unmonitored
            .insert(point.var.clone(), "BadNodeIdUnknown".into());
    }
    let last = &points[256];
    let mut worker =
        OpcUaClientWorker::new(opcua_connection(points.clone()), server, shared.clone());
    worker.tick(0).expect("connect");
    let refused = || {
        shared
            .snapshot()
            .point_statuses
            .iter()
            .filter(|status| {
                status.state == OpcUaClientConnectionState::Faulted
                    && status.detail == "BadNodeIdUnknown"
            })
            .count()
    };
    assert_eq!(refused(), 257);
    shared
        .queue_write(last, Value::Int(7))
        .expect("the command");
    worker.tick(1).expect("the server takes the write");
    assert_eq!(worker.transport().write_batches.len(), 1);
    assert!(shared.snapshot().pending_writes.is_empty());
    assert_eq!(refused(), 257);
    assert!(!shared.snapshot().values.contains_key("point257"));

    worker.mark_reconnecting(2, "connection lost");
    assert_eq!(refused(), 257);
    worker
        .tick(2_002)
        .expect("the server now monitors the nodes");
    worker
        .transport_mut()
        .emit_sample(last, Value::Int(8), 2_003);
    worker.tick(2_003).expect("the first report");
    assert_eq!(refused(), 0);
    assert_eq!(shared.snapshot().values["point257"], Value::Int(8));
}

/// A server that refuses each try to connect and writes down what the connection says meanwhile.
struct RefusingServer {
    shared: OpcUaSharedClientCache,
    tries: Vec<(OpcUaClientConnectionState, String)>,
}

impl OpcUaClientTransport for RefusingServer {
    fn connect(
        &mut self,
        _connection: &OpcUaClientConnectionConfig,
        _sink: OpcUaClientEventSink,
    ) -> Result<OpcUaClientSessionInfo, OpcUaClientBridgeError> {
        let now = self.shared.snapshot();
        self.tries.push((now.state, now.detail));
        Err(OpcUaClientBridgeError::transport("connection refused"))
    }

    fn subscribe_read_points(
        &mut self,
        _points: &[OpcUaClientPointConfig],
        _sink: OpcUaClientEventSink,
    ) -> Result<(), OpcUaClientBridgeError> {
        Ok(())
    }

    fn write_values(
        &mut self,
        _values: &[(OpcUaClientPointConfig, Value)],
    ) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError> {
        Ok(Vec::new())
    }

    fn disconnect(&mut self) -> Result<(), OpcUaClientBridgeError> {
        Ok(())
    }
}

/// Specification 11, "OPC UA client worker, cache, and scalar-output integrity": `connecting` is the
/// first try alone. Catches a server whose computer is off, where a try takes seconds, that looks lost
/// and under way by turns.
#[test]
fn a_lost_server_stays_lost_while_the_client_tries_it_again() {
    let points = vec![opcua_point(
        "line1_temp",
        "ns=2;i=2",
        OpcUaDataType::Float,
        OpcUaClientPointAccess::Read,
    )];
    let shared = OpcUaSharedClientCache::new(&points);
    let server = RefusingServer {
        shared: shared.clone(),
        tries: Vec::new(),
    };
    let mut worker = OpcUaClientWorker::new(opcua_connection(points), server, shared);
    worker.tick(0).expect_err("the server refuses");
    // Two seconds are between two tries.
    worker.tick(2_000).expect_err("it still does");

    let [first, second] = worker.transport().tries.as_slice() else {
        panic!("two tries");
    };
    assert_eq!(first.0, OpcUaClientConnectionState::Connecting);
    assert_eq!(second.0, OpcUaClientConnectionState::Reconnecting);
    assert_eq!(second.1, "connection refused");
}

#[test]
fn current_session_samples_require_exact_configured_identity() {
    let configured = opcua_point(
        "line1_temp",
        "ns=2;i=2",
        OpcUaDataType::Float,
        OpcUaClientPointAccess::Read,
    );
    let cases = [
        (
            "unknown variable",
            opcua_point(
                "other_temp",
                "ns=2;i=2",
                OpcUaDataType::Float,
                OpcUaClientPointAccess::Read,
            ),
        ),
        (
            "wrong node",
            opcua_point(
                "line1_temp",
                "ns=2;i=99",
                OpcUaDataType::Float,
                OpcUaClientPointAccess::Read,
            ),
        ),
        (
            "wrong data type",
            opcua_point(
                "line1_temp",
                "ns=2;i=2",
                OpcUaDataType::Double,
                OpcUaClientPointAccess::Read,
            ),
        ),
        (
            "wrong access",
            opcua_point(
                "line1_temp",
                "ns=2;i=2",
                OpcUaDataType::Float,
                OpcUaClientPointAccess::ReadWrite,
            ),
        ),
    ];

    for (case_name, observed) in cases {
        let storage = storage_with_opcua_globals(vec![("line1_temp", Value::Real(0.0))]);
        let connection = opcua_connection(vec![configured.clone()]);
        let bindings = opcua_bindings(&storage, std::slice::from_ref(&configured));
        let (bridge, mut worker) = OpcUaClientBridge::with_transport(
            connection,
            MockOpcUaClientTransport::default(),
            bindings,
        )
        .expect("bridge");
        worker.tick(0).expect("connect");
        let sink = worker
            .transport()
            .sink
            .clone()
            .expect("connected event sink");

        assert!(sink.publish_sample(OpcUaClientSample {
            var: observed.var,
            node_id: observed.node_id,
            data_type: observed.data_type,
            access: observed.access,
            value: Some(Value::Real(22.5)),
            state: OpcUaClientConnectionState::Connected,
            last_seen_ms: Some(10),
            detail: "mismatched subscription sample".to_string(),
        }));
        worker.tick(10).expect("drain invalid sample");

        let snapshot = bridge.snapshot();
        assert_eq!(
            snapshot.state,
            OpcUaClientConnectionState::Faulted,
            "{case_name}: invalid identity must be a visible fault"
        );
        assert!(
            snapshot.values.is_empty(),
            "{case_name}: invalid identity entered the accepted-value cache"
        );
        assert_eq!(
            snapshot.point_statuses.len(),
            1,
            "{case_name}: invalid identity created a dynamic point status"
        );
        assert_eq!(snapshot.point_statuses[0].var, configured.var);
        assert_eq!(snapshot.point_statuses[0].node_id, configured.node_id);
    }
}

#[test]
fn older_session_callbacks_cannot_regress_reconnected_worker() {
    let storage = storage_with_opcua_globals(vec![("line1_temp", Value::Real(0.0))]);
    let point = opcua_point(
        "line1_temp",
        "ns=2;i=2",
        OpcUaDataType::Float,
        OpcUaClientPointAccess::Read,
    );
    let connection = opcua_connection(vec![point.clone()]);
    let bindings = opcua_bindings(&storage, &[point]);
    let (bridge, mut worker) = OpcUaClientBridge::with_transport(
        connection,
        MockOpcUaClientTransport::default(),
        bindings,
    )
    .expect("bridge");

    worker.tick(0).expect("initial connect");
    let old_sink = worker.transport().sink.clone().expect("initial event sink");
    assert!(old_sink.publish_connection_status(false, 100, "first session lost"));
    worker.tick(100).expect("enter reconnecting");
    worker.tick(2_101).expect("replacement connection");
    assert_eq!(bridge.state(), OpcUaClientConnectionState::Connected);

    assert!(old_sink.publish_session_closed(2_200, "delayed close from first session"));
    worker
        .tick(2_200)
        .expect("drain delayed old-session callback");

    assert_eq!(
        bridge.state(),
        OpcUaClientConnectionState::Connected,
        "a callback from the replaced session regressed current authority"
    );
}

#[test]
fn older_active_session_sample_cannot_replace_newer_value() {
    let storage = storage_with_opcua_globals(vec![("line1_temp", Value::Real(0.0))]);
    let point = opcua_point(
        "line1_temp",
        "ns=2;i=2",
        OpcUaDataType::Float,
        OpcUaClientPointAccess::Read,
    );
    let connection = opcua_connection(vec![point.clone()]);
    let bindings = opcua_bindings(&storage, std::slice::from_ref(&point));
    let (bridge, mut worker) = OpcUaClientBridge::with_transport(
        connection,
        MockOpcUaClientTransport::default(),
        bindings,
    )
    .expect("bridge");

    worker.tick(0).expect("connect");
    worker
        .transport_mut()
        .emit_sample(&point, Value::Real(20.0), 20);
    worker
        .transport_mut()
        .emit_sample(&point, Value::Real(10.0), 10);
    worker.tick(20).expect("drain samples");

    assert_eq!(
        bridge.snapshot().values.get("line1_temp"),
        Some(&Value::Real(20.0)),
        "an older sample replaced the newer accepted value"
    );
}

#[test]
fn write_completion_preserves_newer_pending_generation() {
    for reject_transmitted in [false, true] {
        let mut storage = storage_with_opcua_globals(vec![("line1_setpoint", Value::Real(0.0))]);
        let point = opcua_point(
            "line1_setpoint",
            "ns=2;i=3",
            OpcUaDataType::Float,
            OpcUaClientPointAccess::ReadWrite,
        );
        let connection = opcua_connection(vec![point.clone()]);
        let bindings = opcua_bindings(&storage, std::slice::from_ref(&point));
        let mut bridge = OpcUaClientBridge::new(bindings).expect("bridge");
        let transport = RequeueingTransport {
            shared: bridge.shared.clone(),
            replacement: Value::Real(44.0),
            reject_transmitted,
            ..RequeueingTransport::default()
        };
        let mut worker = OpcUaClientWorker::new(connection, transport, bridge.shared.clone());
        bridge.program_started(&mut storage);
        worker.tick(0).expect("connect");
        bridge
            .apply_inputs_compiled(&mut storage, 9)
            .expect("the scan begins");

        write_global(&mut storage, "line1_setpoint", Value::Real(31.0));
        bridge
            .capture_outputs_compiled(&mut storage, 10)
            .expect("queue transmitted generation");
        worker
            .tick(11)
            .expect("validation rejection remains point-local");

        assert_eq!(
            bridge.pending_write("line1_setpoint"),
            Some(Value::Real(44.0)),
            "completion for an older generation removed its replacement; reject={reject_transmitted}"
        );
    }
}

#[test]
fn non_finite_outputs_cancel_pending_and_allow_later_finite_value() {
    let cases = [
        (
            "REAL NaN",
            OpcUaDataType::Float,
            Value::Real(1.0),
            Value::Real(f32::NAN),
            Value::Real(2.0),
        ),
        (
            "REAL positive infinity",
            OpcUaDataType::Float,
            Value::Real(1.0),
            Value::Real(f32::INFINITY),
            Value::Real(2.0),
        ),
        (
            "LREAL negative infinity",
            OpcUaDataType::Double,
            Value::LReal(1.0),
            Value::LReal(f64::NEG_INFINITY),
            Value::LReal(2.0),
        ),
    ];

    for (case_name, data_type, first, invalid, recovery) in cases {
        let start = match &first {
            Value::Real(_) => Value::Real(0.0),
            _ => Value::LReal(0.0),
        };
        let mut storage = storage_with_opcua_globals(vec![("line1_setpoint", start)]);
        let point = opcua_point(
            "line1_setpoint",
            "ns=2;i=3",
            data_type,
            OpcUaClientPointAccess::ReadWrite,
        );
        let bindings = opcua_bindings(&storage, std::slice::from_ref(&point));
        let mut bridge = OpcUaClientBridge::new(bindings).expect("bridge");
        bridge.program_started(&mut storage);
        bridge
            .apply_inputs_compiled(&mut storage, 1)
            .expect("the scan begins");

        write_global(&mut storage, "line1_setpoint", first.clone());
        bridge
            .capture_outputs_compiled(&mut storage, 1)
            .expect("queue finite baseline");
        assert_eq!(bridge.pending_write("line1_setpoint"), Some(first.clone()));

        write_global(&mut storage, "line1_setpoint", invalid);
        bridge
            .capture_outputs_compiled(&mut storage, 2)
            .expect("reject non-finite output");
        assert_eq!(
            bridge.pending_write("line1_setpoint"),
            None,
            "{case_name}: non-finite output remained queued"
        );
        let status = bridge
            .snapshot()
            .point_statuses
            .into_iter()
            .find(|status| status.var == "line1_setpoint")
            .expect("point status");
        assert_eq!(
            status.state,
            OpcUaClientConnectionState::Faulted,
            "{case_name}"
        );
        assert!(
            status.detail.contains("non-finite"),
            "{case_name}: unexpected detail: {}",
            status.detail
        );

        write_global(&mut storage, "line1_setpoint", recovery.clone());
        bridge
            .capture_outputs_compiled(&mut storage, 3)
            .expect("queue finite recovery");
        assert_eq!(
            bridge.pending_write("line1_setpoint"),
            Some(recovery),
            "{case_name}: finite recovery was suppressed"
        );
    }
}

#[test]
fn worker_shutdown_interrupts_idle_wait_and_revokes_good_authority() {
    let storage = storage_with_opcua_globals(vec![("line1_temp", Value::Real(0.0))]);
    let point = opcua_point(
        "line1_temp",
        "ns=2;i=2",
        OpcUaDataType::Float,
        OpcUaClientPointAccess::Read,
    );
    let connection = opcua_connection(vec![point.clone()]);
    let bindings = opcua_bindings(&storage, &[point]);
    let (bridge, worker) = OpcUaClientBridge::with_transport(
        connection,
        MockOpcUaClientTransport::default(),
        bindings,
    )
    .expect("bridge");
    let thread = worker
        .spawn(std::time::Duration::from_secs(2))
        .expect("spawn worker");

    let connect_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while bridge.state() != OpcUaClientConnectionState::Connected
        && std::time::Instant::now() < connect_deadline
    {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        bridge.state(),
        OpcUaClientConnectionState::Connected,
        "worker did not connect before shutdown probe"
    );

    let started = std::time::Instant::now();
    thread.shutdown().expect("shutdown worker");
    let elapsed = started.elapsed();

    assert!(
        elapsed < std::time::Duration::from_millis(500),
        "idle shutdown waited for the tick interval: {elapsed:?}"
    );
    assert_ne!(
        bridge.state(),
        OpcUaClientConnectionState::Connected,
        "shutdown left stale Good connection authority visible"
    );
}

#[cfg(feature = "opcua-wire")]
#[test]
fn wire_write_status_cardinality_must_match_request() {
    let values = vec![
        (
            opcua_point(
                "line1_a",
                "ns=2;i=3",
                OpcUaDataType::Float,
                OpcUaClientPointAccess::ReadWrite,
            ),
            Value::Real(1.0),
        ),
        (
            opcua_point(
                "line1_b",
                "ns=2;i=4",
                OpcUaDataType::Float,
                OpcUaClientPointAccess::ReadWrite,
            ),
            Value::Real(2.0),
        ),
    ];
    let good = ::opcua::client::prelude::StatusCode::Good;

    for (case_name, statuses) in [
        ("missing result", vec![good]),
        ("extra result", vec![good, good, good]),
    ] {
        let error =
            opcua_write_answers(values.as_slice(), statuses.as_slice()).expect_err(case_name);
        assert!(
            error.message().contains("returned")
                && error.message().contains("status")
                && error.message().contains("requested"),
            "{case_name}: unexpected error: {error}"
        );
    }

    // The server refuses the second value alone. Catches checklist G935: one refused value that
    // faults the points whose values the server took.
    let refused = ::opcua::client::prelude::StatusCode::BadUserAccessDenied;
    let answers = opcua_write_answers(&values, &[good, refused]).expect("a status for each value");
    assert_eq!(answers[0], Ok(()));
    assert_eq!(
        answers[1].as_ref().map_err(OpcUaClientBridgeError::message),
        Err("OPC UA node 'ns=2;i=4' write returned BadUserAccessDenied")
    );
}

#[derive(Clone)]
struct RequeueingTransport {
    shared: OpcUaSharedClientCache,
    replacement: Value,
    reject_transmitted: bool,
    sink: Option<OpcUaClientEventSink>,
}

impl Default for RequeueingTransport {
    fn default() -> Self {
        let point = opcua_point(
            "unused",
            "ns=0;i=0",
            OpcUaDataType::Float,
            OpcUaClientPointAccess::ReadWrite,
        );
        Self {
            shared: OpcUaSharedClientCache::new(&[point]),
            replacement: Value::Real(0.0),
            reject_transmitted: false,
            sink: None,
        }
    }
}

impl OpcUaClientTransport for RequeueingTransport {
    fn connect(
        &mut self,
        connection: &OpcUaClientConnectionConfig,
        sink: OpcUaClientEventSink,
    ) -> Result<OpcUaClientSessionInfo, OpcUaClientBridgeError> {
        self.sink = Some(sink);
        Ok(OpcUaClientSessionInfo {
            requested_timeout_ms: connection.timeout_ms,
            revised_timeout_ms: Some(connection.timeout_ms),
            recovery_detail: None,
        })
    }

    fn subscribe_read_points(
        &mut self,
        _points: &[OpcUaClientPointConfig],
        _sink: OpcUaClientEventSink,
    ) -> Result<(), OpcUaClientBridgeError> {
        Ok(())
    }

    fn write_values(
        &mut self,
        values: &[(OpcUaClientPointConfig, Value)],
    ) -> Result<OpcUaWriteAnswers, OpcUaClientBridgeError> {
        let (point, _) = values.first().expect("transmitted write");
        let _ = self.shared.queue_write(point, self.replacement.clone());
        if self.reject_transmitted {
            Err(OpcUaClientBridgeError::validation(
                "OPC UA transmitted generation rejected",
            ))
        } else {
            Ok(vec![Ok(()); values.len()])
        }
    }

    fn disconnect(&mut self) -> Result<(), OpcUaClientBridgeError> {
        Ok(())
    }
}
