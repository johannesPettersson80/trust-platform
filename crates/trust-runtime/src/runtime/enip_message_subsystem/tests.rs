//! Specification 50 §10 and §7 item 4 at the scan: what the runtime writes into the program's
//! `Comm.EnipMessage` blocks and into the globals of its cyclic points, as a cycle trace keeps it
//! (a change from a link, source 8) and a replay writes it back without a controller; and the
//! block whose worker thread stopped. A message and a connection run on threads of their own in
//! real time, so the tests scan with a pause until what they wait for shows, within a deadline.

use std::thread;
use std::time::{Duration, Instant};

use trust_enip::logix::{code, DataType};
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, Trace};
use trust_runtime_services::simulator_replay::ReplayReport;

use super::super::compiled::trace::{ended_trace, record_cycles};
use crate::debug::{DebugControl, RuntimeEvent};
use crate::enip::fake::Controller;
use crate::enip::parse_enip_toml;
use crate::harness::TestHarness;
use crate::value::{Duration as PlcTime, Value};

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");

/// The task that runs `Main` as `P1`, every 10 ms, which a replay activates as the trace did.
const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The scans of a recording below: room for a message or a connection to answer at the network's
/// own pace.
const RECORDED: u64 = 60;

/// The type of `Buf` below, as the image names an anonymous array (IEC 61131-3 Table 11).
const BUFFER_TYPE: &str = "ARRAY[0..7] OF BYTE";

/// A program whose block `m` reads the tag `tag` of the controller at `port` into `Buf`, a message
/// that it starts itself in its `pulse`-th scan, so that a replay needs no input, or when the test
/// sets `push`. It shows what the block gave it as outputs, which a replay must give again: the
/// bits `done`, `busy` and `failed`, the type code, the bytes counted, and a copy of `Buf`. The
/// addresses are flat byte offsets (specification 44 §12.2): `%QX0.0` to `%QX0.2` in byte 0, `kind`
/// in bytes 2 and 3, `got` in 4 to 7 and `mix` in 8 to 15.
fn message_program(port: u16, tag: &str, pulse: u16) -> String {
    format!(
        "
USING Comm;

PROGRAM Main
VAR
    m : EnipMessage;
    Buf : ARRAY[0..7] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8];
    ticks : UINT;
    push : BOOL;
    execute : BOOL;
    done AT %QX0.0 : BOOL;
    busy AT %QX0.1 : BOOL;
    failed AT %QX0.2 : BOOL;
    kind AT %QW2 : UINT;
    got AT %QD4 : UDINT;
    mix AT %QB8 : ARRAY[0..7] OF BYTE;
    i : INT;
END_VAR
    ticks := ticks + 1;
    execute := (ticks = {pulse}) OR push;
    m(Execute := execute, Host := '127.0.0.1', Port := {port}, Slot := 0, Tag := '{tag}',
      Elements := 1, Timeout := T#2s, Data := Buf);
    done := m.Done;
    busy := m.Busy;
    failed := m.Error;
    kind := m.DataType;
    got := m.Received;
    FOR i := 0 TO 7 DO
        mix[i] := Buf[i];
    END_FOR;
END_PROGRAM
{CONFIG}"
    )
}

/// A program whose global `speed`, with its quality `speed_quality`, a cyclic point binds. It
/// shows them as outputs, which a replay must give again: `shown` in bytes 0 to 3, and `good`, the
/// quality being `Good`, in bit 0 of byte 4.
const POINT_PROGRAM: &str = "
USING Comm;

VAR_GLOBAL
    speed : DINT;
    speed_quality : PointQuality;
END_VAR

PROGRAM Main
VAR_EXTERNAL
    speed : DINT;
    speed_quality : PointQuality;
END_VAR
VAR
    shown AT %QD0 : DINT;
    good AT %QX4.0 : BOOL;
END_VAR
    shown := speed;
    good := speed_quality = PointQuality#Good;
END_PROGRAM
";

/// A simulated controller on this computer that holds each of `tags`, a `DINT` by its name and
/// value.
fn controller(tags: &[(&str, i32)]) -> Controller {
    let controller = Controller::start(0);
    for (name, value) in tags {
        controller.add(
            name,
            DataType::Atomic(code::DINT),
            4,
            value.to_le_bytes().to_vec(),
            true,
        );
    }
    controller
}

/// `source` built, and allowed to reach the controller at `port` as `[runtime.sockets] connect`
/// would (specification 50 §3 item 2).
fn built(source: &str, port: u16) -> TestHarness {
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    let entry = format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("a connect entry");
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![entry], Vec::new()));
    harness
}

/// One scan, 10 ms after the last, which must not fault.
fn scan(harness: &mut TestHarness) {
    harness.advance_time(PlcTime::from_millis(10));
    let result = harness.cycle();
    assert!(
        result.errors.is_empty(),
        "the scan faulted: {:?}",
        result.errors
    );
}

/// Scans, 5 ms of real time apart, until `done` holds, at most 10 s.
fn scan_until(harness: &mut TestHarness, what: &str, done: impl Fn(&TestHarness) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        scan(harness);
        if done(harness) {
            return;
        }
        assert!(Instant::now() < until, "{what} within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Waits, at most 10 s, until `done` holds.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < until, "{what} within 10 s");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Whether the output `path` of the program holds the boolean `expected`.
fn holds(harness: &TestHarness, path: &str, expected: bool) -> bool {
    harness.get_output(path) == Some(Value::Bool(expected))
}

/// The name and the value of the enumeration at `path`.
fn word(harness: &TestHarness, path: &str) -> (String, i64) {
    match harness.get_output(path) {
        Some(Value::Enum(value)) => (value.variant_name().to_string(), value.numeric_value()),
        other => panic!("{path} is {other:?}"),
    }
}

/// The text at `path`.
fn text(harness: &TestHarness, path: &str) -> String {
    match harness.get_output(path) {
        Some(Value::String(text)) => text.to_string(),
        other => panic!("{path} is {other:?}"),
    }
}

/// The recording of [`RECORDED`] scans of `harness`: `waiting` is asked before each scan and says
/// whether it comes 25 ms of real time later, for the network to answer, or at once.
fn recording(harness: &mut TestHarness, mut waiting: impl FnMut(&TestHarness) -> bool) -> Trace {
    let traces = record_cycles(harness.runtime_mut(), RECORDED);
    for _ in 0..RECORDED {
        if waiting(harness) {
            thread::sleep(Duration::from_millis(25));
        }
        scan(harness);
    }
    ended_trace(&traces)
}

/// Each change of `trace`, with the index of its cycle.
fn changes(trace: &Trace) -> Vec<(usize, Change)> {
    trace
        .cycles
        .iter()
        .enumerate()
        .flat_map(|(index, cycle)| {
            cycle
                .changes
                .iter()
                .map(move |change| (index, change.clone()))
        })
        .collect()
}

/// The runtime's write of `bytes` into the buffer `path` names, from its first element.
fn part_write(path: &str, bytes: &[u8]) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::PartWrite {
            path: path.into(),
            type_name: BUFFER_TYPE.into(),
            offset: 0,
            bytes: bytes.to_vec(),
        },
    }
}

/// The runtime's write of `value`, the bytes the variable holds, into the variable `path` of the
/// type `type_name`.
fn variable_write(path: &str, type_name: &str, value: &[u8]) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::VariableWrite {
            path: path.into(),
            type_name: type_name.into(),
            value: value.to_vec(),
        },
    }
}

/// The path of the variable that `change` writes, whole or in part.
fn path_of(change: &Change) -> &str {
    match &change.kind {
        ChangeKind::VariableWrite { path, .. } | ChangeKind::PartWrite { path, .. } => {
            path.as_str()
        }
        other => panic!("a write of a variable was due, not {other:?}"),
    }
}

/// The bytes that the first write of the variable `path` among `changes` gave it.
fn value_of<'a>(changes: &'a [(usize, Change)], path: &str) -> &'a [u8] {
    changes
        .iter()
        .find_map(|(_, change)| match &change.kind {
            ChangeKind::VariableWrite {
                path: written,
                value,
                ..
            } if written == path => Some(value.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a write of {path} among {changes:?}"))
}

/// The changes of `all` that are not the block `m`'s `State`, whose moments are the network's: it
/// goes `Connecting`, `Connected` and so on as a thread of its own gets there.
fn without_state(all: &[(usize, Change)]) -> Vec<(usize, Change)> {
    all.iter()
        .filter(|(_, change)| path_of(change) != "P1.m.State")
        .cloned()
        .collect()
}

/// The report of a replay of `trace` in a build of `source`, which reaches no controller: no
/// connection is started and no address allowed.
fn replayed(source: &str, trace: &Trace) -> ReplayReport {
    let mut replayer =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    replayer
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay")
}

#[test]
fn a_read_is_recorded_by_its_bytes_and_the_outputs_it_changed_and_replays_without_the_controller() {
    // Specification 50 §10 items 1, 2 and 4. The block reads the `DINT` 1234, `16#000004D2`, whose
    // bytes are `D2 04 00 00`, from the tag `Speed`, into `Buf`, which starts `1 2 3 4 5 6 7 8`.
    // In the cycle that the answer reaches the program the runtime writes, in this order: the 4
    // bytes into the variable that `Data` names, `P1.Buf`, at the offset 0 (a change of kind 8),
    // then the outputs whose value it changes: `Busy` from TRUE, which the block's own call
    // set at the rising edge, to FALSE, `Done` to TRUE, `Received` to 4 and `DataType` to the
    // `DINT`'s code `16#00C4` (a change of kind 1 each, in the order of §6 item 2). `Error`,
    // `ErrorID`, `LastError`, `Status` and `ExtStatus` are written with the value they hold, so
    // nothing of them is kept, and the cycle after has the one change `Done` to FALSE. Which cycle
    // that is the network's pace decides, so the test finds it by the bytes, and `State` is left
    // out, as its steps are as slow as the network's. The last cycle's outputs are worked from
    // the program: `done`, `busy` and `failed` FALSE, `kind` `16#00C4`, `got` 4 and `mix` the 4
    // bytes over `5 6 7 8`. The replay, which has no controller, no allow list and no connection,
    // gives the same outputs in every cycle. Catches the bytes not recorded or recorded after the
    // outputs, or by another variable or at another offset; an output recorded at every write
    // (`Status` and the rest in every cycle) or one that is missing; a source other than a link;
    // the changes of a cycle in another cycle; and a replay that skips the bytes (`mix` stays
    // `1 2 3 4 5 6 7 8`) or an output (`busy` stays TRUE, `got` and `kind` stay 0).
    let controller = controller(&[("Speed", 1234)]);
    let source = message_program(controller.port(), "Speed", 5);
    let mut harness = built(&source, controller.port());
    let mut over = false;
    let trace = recording(&mut harness, |harness| {
        over = over || holds(harness, "P1.m.Done", true);
        !over
    });
    assert!(over, "the message came to its end within the recording");

    let all = changes(&trace);
    let arrived = all
        .iter()
        .find_map(|(cycle, change)| {
            matches!(change.kind, ChangeKind::PartWrite { .. }).then_some(*cycle)
        })
        .expect("the bytes into Data are recorded");
    assert!(arrived + 1 < trace.cycles.len(), "the cycle after is there");
    let expected = vec![
        (arrived, part_write("P1.Buf", &[0xD2, 0x04, 0x00, 0x00])),
        (arrived, variable_write("P1.m.Busy", "BOOL", &[0])),
        (arrived, variable_write("P1.m.Done", "BOOL", &[1])),
        (
            arrived,
            variable_write("P1.m.Received", "UDINT", &[4, 0, 0, 0]),
        ),
        (
            arrived,
            variable_write("P1.m.DataType", "UINT", &[0xC4, 0x00]),
        ),
        (arrived + 1, variable_write("P1.m.Done", "BOOL", &[0])),
    ];
    assert_eq!(without_state(&all), expected);

    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(
        last.outputs[..16],
        [0, 0, 0xC4, 0, 4, 0, 0, 0, 0xD2, 4, 0, 0, 5, 6, 7, 8],
        "the bits, kind, got and mix"
    );

    // The controller is gone before the replay: nothing of it is needed.
    drop(controller);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_failed_message_is_recorded_by_the_outputs_it_changed_and_replays() {
    // Specification 50 §10 item 1, §7 and §6 item 2. The tag `Missing` is not in the controller,
    // so the message fails with `TagNotFound`, 10, the general status 4 (§7 items 1 and 3), and the
    // block's outputs change in the cycle that the failure reaches the program, in the order of §6
    // item 2: `Busy` from TRUE to FALSE, `Error` to TRUE, `ErrorID` to `TagNotFound`, `LastError`
    // to the text naming the tag, and `Status` to 4. `Done`, `ExtStatus`, `Received` and `DataType`
    // are written with the value they hold, so the trace keeps nothing of them, and there are no
    // bytes to put into `Data`. The replay gives the same outputs in every cycle (`failed` TRUE,
    // `busy` FALSE, `Buf` unchanged). Catches the failure's outputs not recorded, the text or the
    // cause in another variable, an output written with the value it holds recorded, a change of
    // kind 8 for a message that put nothing into `Data`, and a replay that leaves `Error` FALSE.
    let controller = controller(&[]);
    let source = message_program(controller.port(), "Missing", 5);
    let mut harness = built(&source, controller.port());
    let mut over = false;
    let trace = recording(&mut harness, |harness| {
        over = over || holds(harness, "P1.m.Error", true);
        !over
    });
    assert!(over, "the message failed within the recording");

    let kept = without_state(&changes(&trace));
    let paths: Vec<&str> = kept.iter().map(|(_, change)| path_of(change)).collect();
    assert_eq!(
        paths,
        [
            "P1.m.Busy",
            "P1.m.Error",
            "P1.m.ErrorID",
            "P1.m.LastError",
            "P1.m.Status"
        ]
    );
    let failed = kept[0].0;
    assert!(
        kept.iter().all(|(cycle, _)| *cycle == failed),
        "one cycle: {kept:?}"
    );
    assert!(kept
        .iter()
        .all(|(_, change)| change.source == ChangeSource::Link));
    assert_eq!(value_of(&kept, "P1.m.Busy"), [0]);
    assert_eq!(value_of(&kept, "P1.m.Error"), [1]);
    assert_eq!(value_of(&kept, "P1.m.Status"), [4]);
    // An enumeration's width is its base type's, the cause 10 is the first byte, little-endian.
    let cause = value_of(&kept, "P1.m.ErrorID");
    assert_eq!(cause[0], 10, "TagNotFound");
    assert!(cause[1..].iter().all(|byte| *byte == 0), "{cause:?}");
    let words = value_of(&kept, "P1.m.LastError");
    let needle = b"tag Missing not found in the controller";
    assert!(
        words.windows(needle.len()).any(|window| window == needle),
        "the text names the tag: {words:?}"
    );

    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(
        last.outputs[0], 0b100,
        "failed alone is TRUE in the last cycle"
    );

    drop(controller);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_cyclic_points_value_and_quality_are_recorded_when_they_change_and_replay() {
    // Specification 50 §10 item 3 and §5 item 4. The point `speed` reads the tag `Line1_Speed`,
    // the `DINT` 1234 (bytes `D2 04 00 00`) and later 99 (`63 00 00 00`), which the test sets
    // after 6 scans that hold 1234. The runtime writes the value into the global every scan, but
    // the trace keeps it only when it changes what the global holds: so the global `speed` has two
    // writes in the whole recording, 1234 and 99, whatever the number of scans between them, and
    // `speed_quality` has one, from `Stale` to `Good` (its first byte 1, the rest of its width
    // 0), which comes in the cycle of the first value or after it, and never before, as the value
    // is there when the quality is `Good` (§5 item 5); in a cycle that has both, the value comes
    // first (§5 item 4). Their paths are the globals' names, their sources links. The replay,
    // which starts no connection, gives the same outputs in every cycle, and the last cycle's
    // are `shown` 99 and `good`. Catches a value or a quality that is not recorded, a global
    // recorded at every scan (the value 1234 more than once), a quality recorded before the
    // value, and a replay that leaves the program on `Stale` or on the old value.
    let controller = controller(&[("Line1_Speed", 1234)]);
    let source = format!("{POINT_PROGRAM}{CONFIG}");
    let mut harness = TestHarness::from_sources(&[ALARM, COMM, &source]).expect("a program");
    let text = format!(
        "[[connections]]\nname = \"line1\"\nhost = \"127.0.0.1\"\nport = {}\ncycle_ms = 10\n\
         [[connections.points]]\nvar = \"speed\"\ntag = \"Line1_Speed\"\naccess = \"read\"\n",
        controller.port()
    );
    let config = parse_enip_toml(&text).expect("an enip.toml");
    harness
        .runtime_mut()
        .start_enip_connection(&config.connections[0])
        .expect("the connection starts");

    let mut calm = 0;
    let trace = recording(&mut harness, |harness| {
        if harness.get_output("P1.shown") == Some(Value::DInt(1234)) {
            calm += 1;
            if calm == 6 {
                controller.set_bytes("Line1_Speed", 99_i32.to_le_bytes().to_vec());
            }
        }
        true
    });
    assert_eq!(
        harness.get_output("P1.shown"),
        Some(Value::DInt(99)),
        "the new value arrived within the recording"
    );

    let all = changes(&trace);
    assert!(all
        .iter()
        .all(|(_, change)| change.source == ChangeSource::Link));
    let speeds: Vec<(usize, Change)> = all
        .iter()
        .filter(|(_, change)| path_of(change) == "speed")
        .cloned()
        .collect();
    let values: Vec<Change> = speeds.iter().map(|(_, change)| change.clone()).collect();
    assert_eq!(
        values,
        [
            variable_write("speed", "DINT", &[0xD2, 0x04, 0x00, 0x00]),
            variable_write("speed", "DINT", &[99, 0, 0, 0]),
        ]
    );
    let qualities: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, (_, change))| path_of(change) == "speed_quality")
        .map(|(position, _)| position)
        .collect();
    assert_eq!(qualities.len(), 1, "Stale to Good, once: {all:?}");
    let (cycle, good) = &all[qualities[0]];
    let ChangeKind::VariableWrite {
        type_name, value, ..
    } = &good.kind
    else {
        panic!("a variable's write: {good:?}");
    };
    assert!(type_name.ends_with("PointQuality"), "{type_name}");
    assert_eq!(value[0], 1, "Good");
    assert!(value[1..].iter().all(|byte| *byte == 0), "{value:?}");
    assert!(*cycle >= speeds[0].0, "the value is there when it is Good");
    let first_value = all
        .iter()
        .position(|(_, change)| path_of(change) == "speed")
        .expect("a value");
    assert!(first_value < qualities[0], "the value comes first");

    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(last.outputs[..5], [99, 0, 0, 0, 1], "shown, then good");

    drop(controller);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_block_whose_worker_stopped_fails_in_the_next_scan_and_is_not_busy() {
    // Specification 50 §7 item 4. The block's message is handed to a thread that holds it and
    // answers none (a stand-in for the worker). While the thread lives the block stays `Busy` and
    // shows no error. When the thread ends without an answer, as one that panicked does, its side
    // of the channel is dropped, and the first scan after it fails the message, with the block's
    // outputs written before the program runs: `Error` TRUE, `ErrorID` `Other`, 20, `LastError`
    // `the message's worker stopped`, `Busy` FALSE, `Done` FALSE, `Status`, `ExtStatus`,
    // `Received` and `DataType` 0, and `State` `Failed`, 4 (§9). The link records one `failed`
    // event, for the cause `Other`, as the first failure after the link started (§8 item 2). The
    // next message starts another worker, which reads the tag: the controller sees its session
    // and `Received` is 4. Catches a block that stays `Busy` for ever, an error shown only a scan
    // later or with another cause, `Busy` still TRUE in the scan of the error, a failure that
    // leaves the outputs of a success (`Done`, `Received`), and a stopped worker that is not
    // replaced.
    let controller = controller(&[("Speed", 1234)]);
    let mut harness = built(
        &message_program(controller.port(), "Speed", 0),
        controller.port(),
    );
    let debug = DebugControl::new();
    harness.runtime_mut().set_debug_control(debug.clone());
    scan(&mut harness);
    let ends = harness.runtime_mut().enip_messages_mut().hold_workers();
    assert_eq!(ends.len(), 1, "the program has one block");

    harness
        .try_set_input("P1.push", Value::Bool(true))
        .expect("Execute");
    scan(&mut harness);
    harness
        .try_set_input("P1.push", Value::Bool(false))
        .expect("Execute");
    for _ in 0..4 {
        scan(&mut harness);
    }
    assert!(holds(&harness, "P1.m.Busy", true), "the thread holds it");
    assert!(holds(&harness, "P1.m.Error", false), "nothing failed yet");

    drop(ends);
    wait_until("the thread ends", || {
        harness.runtime_mut().enip_messages_mut().workers_ended()
    });
    scan(&mut harness);
    assert!(holds(&harness, "P1.m.Error", true), "Error, in this scan");
    assert!(
        holds(&harness, "P1.m.Busy", false),
        "not Busy, in this scan"
    );
    assert!(holds(&harness, "P1.m.Done", false));
    assert_eq!(word(&harness, "P1.m.ErrorID"), ("Other".to_string(), 20));
    assert_eq!(
        text(&harness, "P1.m.LastError"),
        "the message's worker stopped"
    );
    assert_eq!(harness.get_output("P1.m.Status"), Some(Value::USInt(0)));
    assert_eq!(harness.get_output("P1.m.ExtStatus"), Some(Value::UInt(0)));
    assert_eq!(harness.get_output("P1.m.Received"), Some(Value::UDInt(0)));
    assert_eq!(harness.get_output("P1.m.DataType"), Some(Value::UInt(0)));
    assert_eq!(word(&harness, "P1.m.State"), ("Failed".to_string(), 4));
    let events: Vec<_> = debug
        .drain_runtime_events()
        .into_iter()
        .filter_map(|event| match event {
            RuntimeEvent::Enip { record, .. } => Some(*record),
            _ => None,
        })
        .collect();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0].event.name(), "failed");
    assert_eq!(events[0].link, "enip_msg:P1.m");
    assert_eq!(events[0].error.as_deref(), Some("Other"));
    assert_eq!(events[0].attempts, Some(1));

    harness
        .try_set_input("P1.push", Value::Bool(true))
        .expect("Execute");
    scan(&mut harness);
    harness
        .try_set_input("P1.push", Value::Bool(false))
        .expect("Execute");
    scan_until(
        &mut harness,
        "the next message comes to its end",
        |harness| holds(harness, "P1.m.Done", true),
    );
    assert!(holds(&harness, "P1.m.Error", false));
    assert_eq!(harness.get_output("P1.m.Received"), Some(Value::UDInt(4)));
    assert_eq!(
        controller.count("register"),
        1,
        "a new worker opened a session for it"
    );
}

#[test]
fn live_industrial_links_message_without_a_link_block() {
    // Specification 50 §9: the block has no destination before its first message. Once the
    // stand-in has answered, its own address and current link state must reach the fleet.
    let controller = controller(&[("Speed", 1234)]);
    let source = message_program(controller.port(), "Speed", 5);
    let mut harness = built(&source, controller.port());
    scan(&mut harness);
    let readings = harness.runtime().industrial_links();
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].reading.name, "enip_msg:P1.m");
    assert_eq!(
        readings[0].reading.state,
        crate::runtime::LinkState::Unknown
    );
    assert!(readings[0].address.is_none());
    scan_until(&mut harness, "a message", |harness| {
        holds(harness, "P1.m.Done", true)
    });
    let readings = harness.runtime().industrial_links();
    let address = format!("127.0.0.1:{}", controller.port());
    assert_eq!(readings[0].address.as_ref(), Some(&address));
    assert_eq!(
        readings[0].reading.state,
        crate::runtime::LinkState::Connected
    );
    assert_eq!(
        readings[0].reading.detail,
        Some(format!("{address} slot 0, tag Speed"))
    );
}

#[test]
fn live_industrial_links_cyclic_without_a_link_block() {
    // Specification 50 §9: the cyclic client is a different link from the message block.
    // The program reads its value, without having to declare any link monitoring code.
    let controller = controller(&[("Speed", 1234)]);
    let source = format!("{POINT_PROGRAM}{CONFIG}");
    let mut harness = built(&source, controller.port());
    let text = format!(
        "[[connections]]\nname = \"line\"\nhost = \"127.0.0.1\"\nport = {}\ncycle_ms = 10\n\
         [[connections.points]]\nvar = \"speed\"\ntag = \"Speed\"\n",
        controller.port()
    );
    let config = parse_enip_toml(&text).expect("enip.toml");
    harness
        .runtime_mut()
        .start_enip_connection(&config.connections[0])
        .expect("start");
    scan_until(&mut harness, "a cyclic read", |harness| {
        holds(harness, "P1.good", true)
    });
    let readings = harness.runtime().industrial_links();
    let address = format!("127.0.0.1:{}", controller.port());
    assert_eq!(readings.len(), 1);
    assert_eq!(readings[0].address.as_ref(), Some(&address));
    assert_eq!(readings[0].reading.name, "enip:line");
    assert_eq!(
        readings[0].reading.state,
        crate::runtime::LinkState::Connected
    );
    let speed = &readings[0].points[0];
    assert_eq!(
        (speed.name.as_str(), speed.value.as_deref()),
        ("speed", Some("1234"))
    );
    assert!(readings[0]
        .reading
        .detail
        .as_deref()
        .unwrap()
        .starts_with(&address));
}
