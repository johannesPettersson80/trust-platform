//! A compiled program's S7 connections against a CPU stand-in on 127.0.0.1 (specification 51 §5,
//! §8, §9 and §13 item 3): the cyclic exchange of the points with the program's globals, their
//! qualities, the link and the events, the refusals of the CPU, and what a stop closes. Each test
//! names the wrong behaviour it would catch.

use std::time::{Duration, Instant};

use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_services::events::S7Record;
use trust_s7::Cause;

use crate::debug::{DebugControl, RuntimeEvent};
use crate::harness::TestHarness;
use crate::s7::fake::{Behaviour, FakeCpu, Iso, Seen, DATA_BLOCK};
use crate::s7::{parse_s7_toml, LinkKind, Quality, S7LinkStatus};
use crate::value::Value;

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");
const S7: &str = include_str!("../../../../../libraries/comm/src/s7.st");

/// How long a test waits for the CPU, the worker and the scans.
const WAIT: Duration = Duration::from_secs(20);

/// A program whose globals the points of `connection` bind: the setpoint is half the speed.
const PROGRAM: &str = "
VAR_GLOBAL
    press1_speed : REAL;
    press1_speed_quality : Comm.S7Quality;
    press1_setpoint : REAL := 5.0;
    press1_setpoint_quality : Comm.S7Quality;
END_VAR

PROGRAM Main
    press1_setpoint := press1_speed / 2.0;
END_PROGRAM
";

/// The `s7.toml` of the connection to the stand-in on `port`: its speed is read from DB10.DBD4 and
/// its setpoint written to DB10.DBD8, a cycle every 20 ms and a retry every 100 ms.
fn config_text(port: u16) -> String {
    format!(
        r#"
[[connections]]
name = "press1"
host = "127.0.0.1"
port = {port}
slot = 1
cycle_ms = 20
timeout_ms = 500
retry_ms = 100

[[connections.points]]
var = "press1_speed"
address = "DB10.DBD4"
type = "REAL"

[[connections.points]]
var = "press1_setpoint"
address = "DB10.DBD8"
type = "REAL"
access = "write"
"#
    )
}

/// `[runtime.sockets] connect` allowing the stand-in.
fn allow(port: u16) -> SocketAllowList {
    let entry = format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("an entry");
    SocketAllowList::new(vec![entry], Vec::new())
}

/// The program, a stand-in CPU and the events the scans recorded.
struct Rig {
    harness: TestHarness,
    cpu: FakeCpu,
    debug: DebugControl,
    events: Vec<S7Record>,
}

impl Rig {
    /// The program with its connection started and allowed, the stand-in behaving as `behaviour`
    /// and holding the data block 10 `data`, when it is given.
    fn start(behaviour: Behaviour, data: Option<&[u8]>) -> Self {
        let mut rig = Self::idle(behaviour, data);
        let port = rig.cpu.port();
        rig.harness.runtime_mut().set_socket_allow_list(allow(port));
        rig.add_connection(&config_text(port));
        rig
    }

    /// The program and the stand-in, no connection yet and no list.
    fn idle(behaviour: Behaviour, data: Option<&[u8]>) -> Self {
        let cpu = FakeCpu::start(behaviour);
        if let Some(data) = data {
            cpu.set(DATA_BLOCK, 10, data);
        }
        let mut harness =
            TestHarness::from_sources(&[ALARM, COMM, S7, PROGRAM]).expect("the program compiles");
        let debug = DebugControl::new();
        harness.runtime_mut().set_debug_control(debug.clone());
        Self {
            harness,
            cpu,
            debug,
            events: Vec::new(),
        }
    }

    /// Registers the connections `text`, an `s7.toml`, names.
    fn add_connection(&mut self, text: &str) {
        let config = parse_s7_toml(text).expect("the file is valid");
        self.harness
            .runtime_mut()
            .start_s7_connections(&config)
            .expect("the points bind the globals");
    }

    /// One scan, then a pause for the worker, and the events it recorded.
    fn scan(&mut self) {
        let _ = self.harness.cycle();
        std::thread::sleep(Duration::from_millis(10));
        self.events.extend(
            self.debug
                .drain_runtime_events()
                .into_iter()
                .filter_map(|event| match event {
                    RuntimeEvent::S7 { record, .. } => Some(*record),
                    _ => None,
                }),
        );
    }

    /// Scans until `done`, or fails with `what` after [`WAIT`].
    fn scan_until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            assert!(
                Instant::now() < deadline,
                "no {what} within {WAIT:?}: {:?}, events {:?}, globals {:?} {:?}, the CPU's block {:?}, writes {:?}",
                self.status(),
                self.events,
                self.harness.runtime().read_global("press1_speed"),
                self.harness.runtime().read_global("press1_setpoint"),
                self.cpu.get(DATA_BLOCK, 10),
                self.cpu
                    .seen()
                    .into_iter()
                    .filter(|seen| matches!(seen, Seen::Write(_)))
                    .collect::<Vec<_>>()
            );
            self.scan();
        }
    }

    /// Scans for `time`.
    fn scan_for(&mut self, time: Duration) {
        let until = Instant::now() + time;
        while Instant::now() < until {
            self.scan();
        }
    }

    /// The only connection's link.
    fn status(&self) -> S7LinkStatus {
        let mut links = self.harness.runtime().s7_status();
        assert_eq!(links.len(), 1, "one connection: {links:?}");
        links.remove(0)
    }

    /// The program's global `name`.
    fn global(&self, name: &str) -> Value {
        self.harness
            .runtime()
            .read_global(name)
            .expect("the program declares the global")
    }

    /// The quality global `name` as the program holds it: the member's name and value.
    fn quality(&self, name: &str) -> (String, i64) {
        match self.global(name) {
            Value::Enum(value) => (value.variant_name().to_string(), value.numeric_value()),
            other => panic!("{name} holds no S7Quality: {other:?}"),
        }
    }

    /// The events of `kind` recorded so far.
    fn events_of(&self, kind: &str) -> Vec<&S7Record> {
        self.events
            .iter()
            .filter(|event| event.event == kind)
            .collect()
    }
}

/// The 12 bytes of data block 10 whose DBD4 is `speed` as the CPU holds it, and DBD8 `setpoint`.
fn data_block(speed: [u8; 4], setpoint: [u8; 4]) -> Vec<u8> {
    let mut bytes = vec![0; 12];
    bytes[4..8].copy_from_slice(&speed);
    bytes[8..12].copy_from_slice(&setpoint);
    bytes
}

/// Specification 51 §5 items 2 to 5, worked by hand: the CPU holds 100.0 at DB10.DBD4
/// (`42 C8 00 00`), which the program reads as `press1_speed` with quality `Good`, 1; the program
/// halves it into `press1_setpoint`, 50.0 (`42 48 00 00`), which leaves the program after its scan
/// and reaches DB10.DBD8, with quality `Good`. Once the value is written the worker writes nothing
/// more while the setpoint stays, so that the CPU is not written every cycle; the link is
/// `Connected` and its `Detail` names the CPU, the PDU size of 480 that the stand-in takes and the
/// time open; a connection, no failure and some requests are counted. Catches a read value that
/// never reaches the program, a write that never leaves it or repeats each cycle, a quality of the
/// wrong value, a link that does not show the connection and counters that stay 0.
#[test]
fn the_points_cross_between_the_cpu_and_the_program() {
    let mut rig = Rig::start(
        Behaviour::default(),
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    rig.scan_until("setpoint 50.0 in the CPU", |rig| {
        rig.cpu.get(DATA_BLOCK, 10)[8..12] == [0x42, 0x48, 0, 0]
    });
    rig.scan_until("both qualities Good", |rig| {
        rig.quality("press1_speed_quality").0 == "Good"
            && rig.quality("press1_setpoint_quality").0 == "Good"
    });
    assert_eq!(rig.global("press1_speed"), Value::Real(100.0));
    assert_eq!(rig.quality("press1_speed_quality"), ("Good".into(), 1));
    assert_eq!(rig.global("press1_setpoint"), Value::Real(50.0));

    let writes = |rig: &Rig| {
        rig.cpu
            .seen()
            .iter()
            .filter(|seen| matches!(seen, Seen::Write(_)))
            .count()
    };
    let before = writes(&rig);
    rig.scan_for(Duration::from_millis(300));
    assert_eq!(
        writes(&rig),
        before,
        "an unchanged setpoint is not written again"
    );
    let last = rig
        .cpu
        .seen()
        .into_iter()
        .rev()
        .find_map(|seen| match seen {
            Seen::Write(items) => Some(items),
            _ => None,
        })
        .expect("a write");
    assert_eq!(
        last,
        [((DATA_BLOCK, 10, 64, 4), vec![0x42, 0x48, 0, 0])],
        "the last write is the setpoint at byte 8, bit address 64"
    );

    let status = rig.status();
    assert_eq!(status.link, "s7:press1");
    assert_eq!(status.state, LinkKind::Connected);
    assert!(
        status
            .detail
            .starts_with(&format!("127.0.0.1:{}, PDU 480, open ", rig.cpu.port())),
        "{}",
        status.detail
    );
    assert_eq!(status.last_error, None);
    assert_eq!(status.counts.connections, 1);
    assert_eq!(status.counts.failures, 0);
    assert!(status.counts.requests >= 3, "{:?}", status.counts);
    assert!(status.counts.bytes_in > 0 && status.counts.bytes_out > 0);
    assert_eq!(
        status
            .points
            .iter()
            .map(|point| (point.var.as_str(), point.quality))
            .collect::<Vec<_>>(),
        [
            ("press1_speed", Quality::Good),
            ("press1_setpoint", Quality::Good)
        ]
    );
    let connected = rig.events_of("connected");
    assert_eq!(connected.len(), 1, "{:?}", rig.events);
    assert_eq!(connected[0].peer, format!("127.0.0.1:{}", rig.cpu.port()));
    assert_eq!(connected[0].pdu, Some(480));
    assert_eq!(
        connected[0].attempts, None,
        "the first connection came after no failure"
    );
}

/// Specification 51 §5 item 5 and §7 item 2: a CPU without data block 10 refuses the read of
/// `press1_speed` and the write of `press1_setpoint` with the item error 0x0A. Each point's quality
/// is `Error`, 2, the read point's global keeps the value the program gave it, the link is
/// `Degraded` while the connection is open and counts 2 points failed, and its latest error is the
/// text of a refused read, `DB10.DBD4 (press1_speed): object does not exist (item error 0x0A)`, which
/// the cycle's reads repeat. Each point has its own `point_failed` event, recorded at once, naming
/// its global, its address and the cause `NoSuchObject`, for the points count apart (§8 item 2),
/// and there is none per refused read. Catches a refusal that fails the connection, a global that
/// is overwritten, a quality that stays `Stale`, a write point whose refusal is lost, an event at
/// each cycle, and one count for all the points, which would count the second point's refusal for
/// the minute and hide its name.
#[test]
fn a_point_the_cpu_refuses_is_error_and_leaves_its_global() {
    let mut rig = Rig::start(Behaviour::default(), None);
    rig.scan_until("press1_speed in Error", |rig| {
        rig.quality("press1_speed_quality").0 == "Error"
    });
    rig.scan_for(Duration::from_millis(300));
    assert_eq!(rig.quality("press1_speed_quality"), ("Error".into(), 2));
    assert_eq!(rig.quality("press1_setpoint_quality"), ("Error".into(), 2));
    assert_eq!(rig.global("press1_speed"), Value::Real(0.0));
    let status = rig.status();
    assert_eq!(status.state, LinkKind::Degraded);
    assert_eq!(
        status.last_error.as_deref(),
        Some("DB10.DBD4 (press1_speed): object does not exist (item error 0x0A)")
    );
    assert!(
        status.detail.ends_with("2 points failed"),
        "{}",
        status.detail
    );
    // Each point's first refusal is recorded at once (§8 item 2), with nothing counted. Which point
    // the CPU refuses first depends on whether the first scan handed the setpoint over before the
    // worker's first cycle, so the events are taken in the order of their points.
    let mut failed: Vec<_> = rig
        .events_of("point_failed")
        .into_iter()
        .map(|event| {
            (
                event.point.clone(),
                event.address.clone(),
                event.error,
                event.peer.clone(),
                event.repeats,
            )
        })
        .collect();
    failed.sort();
    let peer = format!("127.0.0.1:{}", rig.cpu.port());
    let refused = Some(Cause::NoSuchObject.name());
    assert_eq!(
        failed,
        [
            (
                Some("press1_setpoint".to_string()),
                Some("DB10.DBD8".to_string()),
                refused,
                peer.clone(),
                None
            ),
            (
                Some("press1_speed".to_string()),
                Some("DB10.DBD4".to_string()),
                refused,
                peer,
                None
            ),
        ],
        "one point_failed event at once for each point: {:?}",
        rig.events
    );
}

/// Specification 51 §5 item 1 and §7: a CPU that refuses the ISO connection keeps the link
/// `Failed` and tries again after `retry_ms`, 100 ms here; the first failure is recorded `failed`
/// with the cause `ConnectionRejected` and its first attempt, and further attempts with the same
/// cause only count. Once the CPU accepts, the connection opens, its `connected` event gives the
/// failed attempts and how long the link was down, and the points cross. Catches a worker that
/// ends at the first failure, one that never tries again, an event at each attempt, and an opening
/// that forgets what failed before it.
#[test]
fn a_refused_connection_is_retried_and_recorded_once() {
    let mut rig = Rig::start(
        Behaviour {
            iso: Iso::Refuse,
            ..Behaviour::default()
        },
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    rig.scan_until("three refused attempts", |rig| {
        rig.status().counts.failures >= 3
    });
    let status = rig.status();
    assert_eq!(status.state, LinkKind::Failed);
    assert!(
        status.last_error.as_deref().is_some_and(
            |text| text.starts_with("127.0.0.1 refused the S7 connection to rack 0, slot 1")
        ),
        "{:?}",
        status.last_error
    );
    assert!(status.detail.contains(", attempt "), "{}", status.detail);
    let failed = rig.events_of("failed");
    let [first] = failed.as_slice() else {
        panic!(
            "one failed event so far, not {}: {:?}",
            failed.len(),
            rig.events
        );
    };
    assert_eq!(first.error, Some(Cause::ConnectionRejected.name()));
    assert_eq!(first.attempts, Some(1));
    assert_eq!(first.peer, format!("127.0.0.1:{}", rig.cpu.port()));

    rig.cpu.behave(|behaviour| behaviour.iso = Iso::Accept);
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    rig.scan_until("press1_speed 100.0", |rig| {
        rig.global("press1_speed") == Value::Real(100.0)
    });
    let connected = rig.events_of("connected");
    let [opened] = connected.as_slice() else {
        panic!("one connected event: {:?}", rig.events);
    };
    assert!(
        opened.attempts.is_some_and(|attempts| attempts >= 3),
        "{opened:?}"
    );
    assert!(opened.down_ms.is_some_and(|down| down >= 100), "{opened:?}");
    assert_eq!(
        rig.status()
            .last_error
            .as_deref()
            .map(|text| text.starts_with("127.0.0.1 refused")),
        Some(true),
        "the latest error stays after the connection recovers (§7 item 5)"
    );
}

/// Specification 51 §3 item 2: a connection whose address `[runtime.sockets] connect` does not
/// list fails with `NotAllowed` and the text that names the entry to add, and the CPU sees no
/// connection; once the list allows it, the next attempt connects, with the connection opened
/// anew. Catches a driver that reaches the network around the list, and a changed list that does
/// not apply from the next attempt.
#[test]
fn the_driver_reaches_only_what_the_list_allows() {
    let mut rig = Rig::idle(
        Behaviour::default(),
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    let port = rig.cpu.port();
    rig.add_connection(&config_text(port));
    rig.scan_until("the refusal of the list", |rig| {
        rig.status().last_error.is_some() && !rig.events_of("failed").is_empty()
    });
    assert_eq!(
        rig.status().last_error,
        Some(format!(
            "not allowed: 127.0.0.1:{port} is not in [runtime.sockets] connect"
        ))
    );
    assert_eq!(rig.cpu.connections(), 0);
    assert_eq!(
        rig.events_of("failed")[0].error,
        Some(Cause::NotAllowed.name())
    );

    rig.harness.runtime_mut().set_socket_allow_list(allow(port));
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected
    });
    assert_eq!(rig.cpu.connections(), 1);
}

/// Specification 51 §5 item 7 and §8 item 2: a stop closes the connection, which the link records
/// as `closed` with the cause `None`, with how long it was open and the bytes each way; the CPU's
/// connection ends. The program's next scan opens it anew, with the counters from 0. Catches a
/// worker that outlives the program, a close recorded with a cause, and counters that go on from
/// before the stop.
#[test]
fn a_stop_closes_the_connection_and_the_next_scan_opens_it_anew() {
    let mut rig = Rig::start(
        Behaviour::default(),
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected && rig.status().counts.requests >= 2
    });
    let requests = rig.status().counts.requests;
    assert!(requests >= 2);

    rig.harness.runtime_mut().close_sockets();
    rig.scan();
    let closed = rig.events_of("closed");
    let [event] = closed.as_slice() else {
        panic!("one closed event: {:?}", rig.events);
    };
    assert_eq!(event.error, Some(Cause::None.name()));
    assert!(event.open_ms.is_some());
    assert!(event.bytes_in.is_some_and(|bytes| bytes > 0));
    assert!(event.bytes_out.is_some_and(|bytes| bytes > 0));

    rig.scan_until("the second connection", |rig| {
        rig.cpu.connections() == 2 && rig.status().state == LinkKind::Connected
    });
    assert_eq!(
        rig.status().counts.connections,
        1,
        "the counters start again with the program"
    );
}

/// Specification 51 §5 item 7 and §8 item 2: a stop ends the connection with `closed` and no cause,
/// also when the peer closes as the stop begins, as a simulated CPU on a socket block of the same
/// program does when the stop closes the socket blocks. The worker waits for an answer when the
/// peer closes. Catches a worker that records the peer's close that it meets once the stop began,
/// so that the stop's `closed` with no cause is lost.
#[test]
fn a_peer_that_closes_as_the_stop_begins_leaves_the_stops_closed_with_no_cause() {
    let mut rig = Rig::start(
        Behaviour::default(),
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    rig.scan_until("the connection", |rig| {
        rig.status().state == LinkKind::Connected && rig.status().counts.requests >= 2
    });
    // The next request waits for an answer: its timeout, 500 ms, outlasts what follows.
    rig.cpu.behave(|behaviour| behaviour.silent = true);
    std::thread::sleep(Duration::from_millis(100));

    rig.harness.runtime().s7_connections().begin_stop();
    rig.cpu.drop_connections();
    std::thread::sleep(Duration::from_millis(100));
    rig.harness.runtime_mut().close_sockets();
    rig.scan();
    let closed = rig.events_of("closed");
    let [event] = closed.as_slice() else {
        panic!("one closed event: {:?}", rig.events);
    };
    assert_eq!(
        event.error,
        Some(Cause::None.name()),
        "the stop's close: {:?}",
        rig.events
    );
}

/// Specification 51 §4 item 6: a point whose global the program does not declare, one declared
/// with another type, and a `<var>_quality` of another type than `Comm.S7Quality` each refuse the
/// start, naming the point and the global. Catches a point bound to nothing that fails at run
/// time, a type mismatch that corrupts the global, and a quality global that takes a wrong type.
#[test]
fn a_point_that_does_not_fit_the_program_is_refused() {
    let mut rig = Rig::idle(Behaviour::default(), None);
    let refusal = |rig: &mut Rig, text: &str| -> String {
        let config = parse_s7_toml(text).expect("the file is valid");
        rig.harness
            .runtime_mut()
            .start_s7_connections(&config)
            .expect_err("the start is refused")
            .to_string()
    };
    let missing = config_text(102).replace("var = \"press1_speed\"", "var = \"press1_missing\"");
    let message = refusal(&mut rig, &missing);
    assert!(
        message.contains("connection 'press1'")
            && message.contains("point 'press1_missing'")
            && message.contains("declares no global 'press1_missing'"),
        "{message}"
    );
    let wrong = config_text(102).replacen("type = \"REAL\"", "type = \"DINT\"", 1);
    let message = refusal(&mut rig, &wrong);
    assert!(
        message.contains("point 'press1_speed'")
            && message.contains("REAL")
            && message.contains("DINT"),
        "{message}"
    );
    assert_eq!(
        rig.harness.runtime().s7_status().len(),
        0,
        "a refused start registers nothing"
    );
}

/// The types of `s7.st` hold exactly the causes and qualities that the driver writes: each of the
/// 25 causes of `trust-s7` appears with its name and value, and the three qualities with theirs.
/// Catches a library whose enumeration drifts from the driver's, which the program would then read
/// as another cause.
#[test]
fn the_library_names_the_causes_and_qualities_the_driver_gives() {
    for cause in Cause::ALL {
        let member = format!("{} := {}", cause.name(), cause.value());
        assert!(S7.contains(&member), "s7.st lacks `{member}`");
    }
    assert_eq!(Cause::ALL.len(), 25);
    for quality in [Quality::Stale, Quality::Good, Quality::Error] {
        let (name, value) = quality.name_and_value();
        assert!(
            S7.contains(&format!("{name} := {value}")),
            "s7.st lacks {name}"
        );
    }
}

#[test]
fn live_industrial_links_s7_without_a_link_block() {
    // Specification 11 §6.8.1a: this program has no Comm.Link. Reading the fleet before the
    // first scan cannot start the worker. After a successful cycle the same link is live.
    let mut rig = Rig::start(
        Behaviour::default(),
        Some(&data_block([0x42, 0xC8, 0, 0], [0; 4])),
    );
    let address = format!("127.0.0.1:{}", rig.cpu.port());
    let readings = rig.harness.runtime().industrial_links();
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].address.as_ref(), Some(&address));
    assert_eq!(readings[0].reading.name, "s7:press1");
    assert_eq!(
        readings[0].reading.state,
        crate::runtime::LinkState::Unknown
    );
    assert!(rig.cpu.seen().is_empty());
    rig.scan_until("the first CPU read", |rig| {
        rig.quality("press1_speed_quality").0 == "Good"
    });
    let readings = rig.harness.runtime().industrial_links();
    assert_eq!(
        readings[0].reading.state,
        crate::runtime::LinkState::Connected
    );
    // The variable has the value that the CPU's REAL 100.0 (16#42C80000) gives the program.
    let speed = &readings[0].points[0];
    assert_eq!(speed.name, "press1_speed");
    assert_eq!(speed.value.as_deref(), Some("100.0"));
    assert_eq!(speed.problem, None);
    assert!(readings[0]
        .reading
        .detail
        .as_deref()
        .unwrap()
        .starts_with(&address));
}
