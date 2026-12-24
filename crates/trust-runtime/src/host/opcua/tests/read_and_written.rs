//! The points that the server and the program share (specification 11, "Points that are read and
//! written"): the server's reports, the scans and the client's turns, each in a fixed order.
use super::*;

/// The `read_write` point `command` of the type `INT`, whose global starts at 5. The server samples
/// its nodes every 100 ms.
struct Rig {
    globals: NamedGlobals,
    point: OpcUaClientPointConfig,
    bridge: OpcUaClientBridge,
    worker: OpcUaClientWorker<MockOpcUaClientTransport>,
    now_ms: u64,
}

impl Rig {
    /// The client is connected, and the server has not reported a value yet.
    fn connected() -> Self {
        let mut globals = storage_with_opcua_globals(vec![("command", Value::Int(5))]);
        let access = OpcUaClientPointAccess::ReadWrite;
        let point = opcua_point("command", "ns=2;i=3", OpcUaDataType::Int16, access);
        let mut connection = opcua_connection(vec![point.clone()]);
        connection.timeout_ms = 60_000;
        let server = MockOpcUaClientTransport {
            sampling_interval_ms: 100,
            ..Default::default()
        };
        let bindings = opcua_bindings(&globals, std::slice::from_ref(&point));
        let (mut bridge, mut worker) =
            OpcUaClientBridge::with_transport(connection, server, bindings).expect("the bridge");
        bridge.program_started(&mut globals);
        worker.tick(0).expect("the client connects");
        Self {
            globals,
            point,
            bridge,
            worker,
            now_ms: 0,
        }
    }

    /// The client is connected, and a scan gave the program the 40 that the server reported.
    fn new() -> Self {
        let mut rig = Self::connected();
        rig.report(40);
        assert_eq!(rig.scan(None), 40);
        rig
    }

    /// The server reports `value`.
    fn report(&mut self, value: i16) {
        self.now_ms += 1;
        let server = self.worker.transport_mut();
        server.emit_sample(&self.point, Value::Int(value), self.now_ms);
        self.worker.tick(self.now_ms).expect("the client's turn");
    }

    /// The server's heartbeat comes at `at_ms`.
    fn heartbeat(&mut self, at_ms: u64) {
        self.now_ms = at_ms;
        self.worker.transport_mut().emit_heartbeat(at_ms);
        self.worker.tick(at_ms).expect("the client's turn");
    }

    /// Something of the runtime's side gives the global `value`.
    fn set(&mut self, value: i16) {
        write_global(&mut self.globals, "command", Value::Int(value));
    }

    fn held(&self) -> i16 {
        match self.globals.0["command"] {
            Value::Int(value) => value,
            ref other => panic!("no INT: {other:?}"),
        }
    }

    /// One scan, in which the program sets the global to `sets`, if to anything. What it found there.
    fn scan_alone(&mut self, sets: Option<i16>) -> i16 {
        self.now_ms += 1;
        self.bridge
            .apply_inputs_compiled(&mut self.globals, self.now_ms)
            .expect("the inputs");
        let found = self.held();
        if let Some(value) = sets {
            self.set(value);
        }
        self.bridge
            .capture_outputs_compiled(&mut self.globals, self.now_ms)
            .expect("the outputs");
        found
    }

    /// [`Self::scan_alone`] and then the client's turn, which sends what the scan changed.
    fn scan(&mut self, sets: Option<i16>) -> i16 {
        let found = self.scan_alone(sets);
        self.worker.tick(self.now_ms).expect("the client's turn");
        found
    }

    /// Every value that the server was given, in order.
    fn written(&self) -> Vec<Value> {
        let batches = self.worker.transport().write_batches.iter().flatten();
        batches.map(|(_, value)| value.clone()).collect()
    }
}

fn ints<const N: usize>(values: [i16; N]) -> Vec<Value> {
    values.map(Value::Int).to_vec()
}

/// The program sets 1 and takes it back to the server's 40 in the next scan but one, before the
/// server reported anything. Both go out, and the variable never shows a value of before a write:
/// not the 40 of before the first one, nor the 1 that the server reports after it took the 40.
/// Another client's 41 comes in. Catches checklist G926: 40 put back over the 1, so that the program's
/// own 40 is no change and the server keeps 1 for good.
#[test]
fn a_command_that_is_taken_back_before_a_report_reaches_the_server() {
    let mut rig = Rig::new();
    assert_eq!(rig.scan(Some(1)), 40);
    assert_eq!(rig.scan(None), 1);
    assert_eq!(rig.scan(Some(40)), 1);
    assert_eq!(rig.written(), ints([1, 40]));

    rig.report(1);
    assert_eq!(rig.scan(None), 40);
    rig.report(40);
    assert_eq!(rig.scan(None), 40);
    rig.report(41);
    assert_eq!(rig.scan(None), 41);
    assert_eq!(rig.written(), ints([1, 40]));
}

/// A program that sets 1 in every scan gives the server one write, before the server reports it and
/// after. Catches checklist G926: the old value put back in each scan, over which the program's 1 is a
/// new change.
#[test]
fn a_command_that_is_given_in_every_scan_is_sent_once() {
    let mut rig = Rig::new();
    for _ in 0..5 {
        rig.scan(Some(1));
    }
    rig.report(1);
    for _ in 0..5 {
        rig.scan(Some(1));
    }
    assert_eq!(rig.written(), ints([1]));
}

/// The server takes the 1 and reports nothing, since its program put 40 back before it sampled the
/// node. The third heartbeat that comes 100 ms after the answer or later gives the program the 40 again.
/// One that reports a 7 before that, which may be older than the write, gives it the 7 then. Catches a
/// variable that shows 1 for good, one that falls back before the server sampled the node, and a 7
/// that is lost.
#[test]
fn what_the_server_holds_counts_again_once_it_sampled_the_node() {
    for (reported, then) in [(None, 40), (Some(7), 7)] {
        let mut rig = Rig::new();
        assert_eq!(rig.scan(Some(1)), 40);
        let answered = rig.now_ms;
        if let Some(value) = reported {
            rig.report(value);
        }
        // The answer took at most the seconds until the later ones.
        for at in [50, 80, 99, 5_000, 5_010] {
            rig.heartbeat(answered + at);
        }
        assert_eq!(rig.scan(None), 1);
        rig.heartbeat(answered + 5_020);
        assert_eq!(rig.scan(None), then);
        assert_eq!(rig.written(), ints([1]));
    }
}

/// A report of 1 before the answer cannot confirm the write of 1. Nor can a 7 received
/// before the answer move freshness back. The last report counts on the third heartbeat.
#[test]
fn reports_during_a_write_do_not_confirm_or_replace_it() {
    for before_answer in [true, false] {
        let mut rig = Rig::new();
        rig.scan_alone(Some(1));
        let mut server = MockOpcUaClientTransport {
            sink: rig.worker.transport().sink.clone(),
            ..Default::default()
        };
        rig.worker
            .tick_with_clock(90, || {
                server.emit_sample(&rig.point, Value::Int(1), 100);
                if before_answer {
                    server.emit_sample(&rig.point, Value::Int(7), 101);
                }
                110
            })
            .expect("the server takes 1 at 110 ms");
        rig.worker
            .tick(111)
            .expect("reports from before the answer");
        let snapshot = rig.bridge.snapshot();
        assert_eq!(snapshot.point_statuses[0].last_seen_ms, Some(110));
        assert_eq!(snapshot.values["command"], Value::Int(1));
        rig.now_ms = 111;
        if !before_answer {
            rig.report(7);
        }
        assert_eq!(rig.scan(None), 1);
        rig.heartbeat(210);
        rig.heartbeat(211);
        assert_eq!(rig.scan(None), 1);
        rig.heartbeat(213);
        assert_eq!(rig.scan(None), 7);
    }
}

/// Only heartbeats at least one sampling interval after the answer count. Counting from the
/// start of the turn at 10 ms would release the written 1 on the heartbeat at 601 ms.
#[test]
fn the_three_heartbeats_count_from_the_write_answer() {
    let mut rig = Rig::new();
    rig.scan_alone(Some(1));
    rig.worker
        .tick_with_clock(10, || 500)
        .expect("the server takes 1 at 500 ms");
    for at in [599, 600, 601] {
        rig.heartbeat(at);
    }
    assert_eq!(rig.scan_alone(None), 1);
    rig.heartbeat(603);
    assert_eq!(rig.scan(None), 40);
}

/// Only plain Good confirms 120. GoodClamped must release even an earlier write's hold on reports,
/// without showing 120 as live or waiting three heartbeats for 100.
#[cfg(feature = "opcua-wire")]
#[test]
fn a_clamped_write_uses_the_servers_report_immediately() {
    for (mut rig, reported) in [(Rig::new(), Some(40)), (Rig::connected(), None)] {
        rig.scan(Some(50));
        if reported.is_some() {
            rig.report(40);
        }
        rig.worker.transport_mut().write_status = Some(::opcua::types::StatusCode::GoodClamped);
        rig.scan(Some(120));

        let snapshot = rig.bridge.snapshot();
        let status = &snapshot.point_statuses[0];
        assert_eq!(status.value, reported.map(Value::Int));
        assert_eq!(
            snapshot.values.get("command"),
            reported.map(Value::Int).as_ref()
        );
        assert!(status.detail.contains("took another value"));
        assert!(status.detail.contains("GoodClamped"));
        assert!(snapshot.pending_writes.is_empty());
        if reported.is_some() {
            assert_eq!(rig.scan(None), 40);
        }
        rig.report(100);
        assert_eq!(rig.scan(None), 100);
        assert_eq!(rig.written(), ints([50, 120]));
    }
}

/// A refused write must not keep the global at 120 after the server clamps it to the last
/// reported 40. An independent failure of the reading must still keep that 40 out.
#[cfg(feature = "opcua-wire")]
#[test]
fn a_clamped_write_clears_only_the_write_fault() {
    use super::OpcUaClientConnectionState::{Connected, Faulted, Stale};
    use ::opcua::types::StatusCode;

    for (state, reason, held) in [
        (Connected, "GoodClamped", 40),
        (Stale, "BadSensorFailure", 120),
        (Faulted, "outside the subrange", 120),
    ] {
        let mut rig = Rig::new();
        if state == Stale {
            rig.now_ms += 1;
            super::subscription_freshness::emit_bad_status(
                rig.worker.transport(),
                &rig.point,
                rig.now_ms,
            );
            rig.worker.tick(rig.now_ms).expect("a failed reading");
        } else if state == Faulted {
            rig.bridge.shared.refuse_sample(
                &rig.point,
                Some(&Value::Int(40)),
                rig.now_ms,
                reason.into(),
            );
        }
        rig.worker.transport_mut().write_status = Some(StatusCode::BadUserAccessDenied);
        rig.scan(Some(50));
        assert_eq!(rig.bridge.snapshot().point_statuses[0].state, Faulted);
        rig.worker.transport_mut().write_status = Some(StatusCode::GoodClamped);
        rig.scan(Some(120));
        let snapshot = rig.bridge.snapshot();
        let status = &snapshot.point_statuses[0];
        assert!(status.detail.contains("GoodClamped"));
        assert_eq!(status.state, state);
        assert!(status.detail.contains(reason));
        assert_eq!(rig.scan(None), held);
    }
}

/// A tool or the HMI writes 2 between two scans, once in the same moment in which the server reports 41.
/// The program runs with the 2, and the server gets it. Catches checklist G929: the server's value put
/// over it before the program ran.
#[test]
fn a_tools_change_goes_to_the_server() {
    for reported in [None, Some(41)] {
        let mut rig = Rig::new();
        rig.set(2);
        if let Some(value) = reported {
            rig.report(value);
        }
        assert_eq!(rig.scan(None), 2);
        assert_eq!(rig.scan(None), 2);
        assert_eq!(rig.written(), ints([2]));
    }
}

/// The client sees the starting 5 before the first tool write. Taking 7 for the starting value
/// would let the server's 40 overwrite it before the program runs.
#[test]
fn a_tools_first_write_precedes_the_first_input() {
    let mut rig = Rig::connected();
    rig.report(40);
    rig.set(7);
    assert_eq!(rig.scan(None), 7);
    assert_eq!(rig.written(), ints([7]));
}

/// A point whose type changes starts afresh. A queued INT 300 must not reach the server on
/// reconnect after its global became a SINT, and a late answer for 300 must not confirm a new write.
#[test]
fn a_changed_type_drops_the_command_and_its_generation() {
    use trust_runtime_core::native::image::type_kind;
    use trust_runtime_core::native::memory::TypeShape;

    let mut rig = Rig::new();
    rig.bridge.bindings[0].shape = TypeShape::Elementary(type_kind::INT);
    rig.worker.mark_reconnecting(10, "offline");
    rig.scan_alone(Some(300));
    let generation = rig.bridge.shared.pending_write_batch()["command"].generation;
    let mut changed = rig.bridge.bindings.clone();
    changed[0].shape = TypeShape::Elementary(type_kind::SINT);
    rig.bridge.rebind(changed);
    assert_eq!(rig.bridge.pending_write("command"), None);
    rig.worker.tick(2_010).expect("reconnect");
    assert_eq!(rig.written(), ints([]));

    let cache = &rig.bridge.shared;
    cache.queue_write(&rig.point, Value::SInt(7)).expect("7");
    cache.accept_write(&rig.point, generation, 2_011, 2_111);
    assert_eq!(rig.bridge.pending_write("command"), Some(Value::SInt(7)));
}

/// The 5 with which the global starts is never sent, and the server's 40 replaces it, also after a
/// restart, which drops the 1 that waits. Catches checklist G917: a runtime that starts and gives the
/// server its program's initial value, and a command of before the restart that goes out after it.
#[test]
fn the_value_of_a_start_is_never_sent() {
    let mut rig = Rig::connected();
    assert_eq!(rig.scan(None), 5);
    assert_eq!(rig.scan(None), 5);
    rig.report(40);
    assert_eq!(rig.scan(None), 40);

    rig.scan_alone(Some(1));
    rig.set(5);
    rig.bridge.program_started(&mut rig.globals);
    assert_eq!(rig.scan(None), 40);
    assert_eq!(rig.written(), ints([]));
}

/// The program sets 7 in its first scan, before the server reported anything. The server gets it, and
/// its first report, the 40 of before the write, does not come back over it. Catches a first
/// assignment that is taken for the value of the start.
#[test]
fn what_the_program_sets_in_its_first_scan_goes_out() {
    let mut rig = Rig::connected();
    assert_eq!(rig.scan(Some(7)), 5);
    rig.report(40);
    assert_eq!(rig.scan(None), 7);
    rig.report(7);
    assert_eq!(rig.scan(None), 7);
    assert_eq!(rig.written(), ints([7]));
}

/// The server refuses the value of `limit` and takes the one of `command`, which stand in one batch.
/// `limit` shows the server's status and `command` is live. Catches checklist G935: every point of the
/// batch faulted by the one value that the server refused.
#[test]
fn a_refused_value_leaves_the_others_of_its_batch_written() {
    let mut globals =
        storage_with_opcua_globals(vec![("command", Value::Int(0)), ("limit", Value::Int(0))]);
    let access = OpcUaClientPointAccess::ReadWrite;
    let points = [("command", "ns=2;i=3"), ("limit", "ns=2;i=4")]
        .map(|(var, node)| opcua_point(var, node, OpcUaDataType::Int16, access));
    let server = MockOpcUaClientTransport {
        refused: Some("limit"),
        ..Default::default()
    };
    let bindings = opcua_bindings(&globals, &points);
    let connection = opcua_connection(points.to_vec());
    let (mut bridge, mut worker) =
        OpcUaClientBridge::with_transport(connection, server, bindings).expect("the bridge");
    bridge.program_started(&mut globals);
    worker.tick(0).expect("the client connects");
    bridge
        .apply_inputs_compiled(&mut globals, 1)
        .expect("the inputs");
    write_global(&mut globals, "command", Value::Int(1));
    write_global(&mut globals, "limit", Value::Int(2));
    bridge
        .capture_outputs_compiled(&mut globals, 1)
        .expect("the outputs");
    worker.tick(1).expect("the client's turn");

    assert_eq!(worker.transport().write_batches.len(), 1);
    assert_eq!(worker.transport().write_batches[0].len(), 2);
    let snapshot = bridge.snapshot();
    assert_eq!(snapshot.pending_writes.len(), 0);
    let status = |var: &str| {
        let mut statuses = snapshot.point_statuses.iter();
        let status = statuses.find(|status| status.var == var);
        status.expect("the point's status")
    };
    let (live, faulted) = (
        OpcUaClientConnectionState::Connected,
        OpcUaClientConnectionState::Faulted,
    );
    assert_eq!(status("command").state, live);
    assert_eq!(status("command").value, Some(Value::Int(1)));
    assert_eq!(status("limit").state, faulted);
    assert_eq!(
        status("limit").detail,
        "OPC UA client write rejected: OPC UA node 'ns=2;i=4' write returned BadUserAccessDenied"
    );
}

/// `global.command` and `COMMAND` name one variable, so a file binds it once. Catches two points that
/// each write the other's value back to its own node.
#[test]
fn a_variable_has_one_point_however_its_name_is_written() {
    let config = |second: &str| {
        let points = [("command", 3), (second, 4)].map(|(var, node)| {
            format!("[[connections.points]]\nvar = \"{var}\"\nnode_id = \"ns=2;i={node}\"\ntype = \"int\"\n")
        });
        format!(
            "[[connections]]\nname = \"line1\"\nendpoint_url = \"opc.tcp://127.0.0.1:4840\"\n{}",
            points.concat()
        )
    };
    parse_opcua_client_toml(&config("other")).expect("two variables");
    for second in ["COMMAND", "global.command"] {
        let refused = parse_opcua_client_toml(&config(second)).expect_err(second);
        let why = format!("OPC UA point '{second}' is bound more than once");
        assert!(refused.to_string().contains(&why), "{refused}");
    }
}
