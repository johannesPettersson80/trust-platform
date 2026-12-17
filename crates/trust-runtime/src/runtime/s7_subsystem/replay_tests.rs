//! Specification 51 §12 at the scan: what the runtime writes into the program's `Comm.S7Get` and
//! `Comm.S7Put` blocks and into the globals of its points, as a cycle trace keeps it (a change from
//! a link, source 8), and a replay writes it back without a CPU. A connection runs on a worker
//! thread in real time, so the tests scan with a pause until what they wait for shows, within a
//! deadline.

use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, Trace};
use trust_runtime_services::simulator_replay::ReplayReport;

use super::super::compiled::trace::{ended_trace, record_cycles};
use crate::harness::TestHarness;
use crate::s7::fake::{Behaviour, FakeCpu, DATA_BLOCK};
use crate::s7::{parse_s7_toml, LinkKind};
use crate::value::{Duration as PlcTime, Value};

const ALARM: &str = include_str!("../../../../../libraries/alarm/src/alarm.st");
const COMM: &str = include_str!("../../../../../libraries/comm/src/comm.st");
const S7: &str = include_str!("../../../../../libraries/comm/src/s7.st");

/// The task that runs `Main` as `P1`, every 10 ms, which a replay activates as the trace did.
const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The scans of a recording below: room for a request to answer at the network's own pace.
const RECORDED: u64 = 60;

/// The type of `Buf` below, as the image names an anonymous array (IEC 61131-3 Table 11).
const BUFFER_TYPE: &str = "ARRAY[0..7] OF BYTE";

/// A program whose get `g` reads 4 bytes at `address` of the connection `press1` into `Buf`, at the
/// rising edge of `push`, which a test sets before it records. It shows what the block gave it as
/// outputs, which a replay must give again: the bits `done`, `busy` and `failed`, the bytes
/// counted, and a copy of `Buf`. The addresses are flat byte offsets (specification 44 §12.2):
/// `%QX0.0` to `%QX0.2` in byte 0, `got` in bytes 4 to 7 and `mix` in 8 to 15.
fn get_program(address: &str) -> String {
    format!(
        "
PROGRAM Main
VAR
    g : Comm.S7Get;
    Buf : ARRAY[0..7] OF BYTE := [1, 2, 3, 4, 5, 6, 7, 8];
    push : BOOL;
    done AT %QX0.0 : BOOL;
    busy AT %QX0.1 : BOOL;
    failed AT %QX0.2 : BOOL;
    got AT %QD4 : UDINT;
    mix AT %QB8 : ARRAY[0..7] OF BYTE;
    i : INT;
END_VAR
    g(Req := push, Connection := 'press1', Address := '{address}', Length := 4, Data := Buf);
    done := g.Done;
    busy := g.Busy;
    failed := g.Error;
    got := g.Received;
    FOR i := 0 TO 7 DO
        mix[i] := Buf[i];
    END_FOR;
END_PROGRAM
{CONFIG}"
    )
}

/// A program whose put `w` writes the first 2 bytes of `Src` to `DB10.DBB8` of the connection
/// `press1` at the rising edge of `push`. It shows the bits `done`, `busy` and `failed` as outputs,
/// in byte 0.
fn put_program() -> String {
    format!(
        "
PROGRAM Main
VAR
    w : Comm.S7Put;
    Src : ARRAY[0..7] OF BYTE := [16#11, 16#22, 16#33, 16#44, 16#55, 16#66, 16#77, 16#88];
    push : BOOL;
    done AT %QX0.0 : BOOL;
    busy AT %QX0.1 : BOOL;
    failed AT %QX0.2 : BOOL;
END_VAR
    w(Req := push, Connection := 'press1', Address := 'DB10.DBB8', Length := 2, Data := Src);
    done := w.Done;
    busy := w.Busy;
    failed := w.Error;
END_PROGRAM
{CONFIG}"
    )
}

/// A program whose global `press1_speed`, with its quality `press1_speed_quality`, a point of the
/// connection binds. It shows them as outputs, which a replay must give again: `shown` in bytes 0
/// to 3, and `good`, the quality being `Good`, in bit 0 of byte 4.
fn point_program() -> String {
    format!(
        "
USING Comm;

VAR_GLOBAL
    press1_speed : DINT;
    press1_speed_quality : S7Quality;
END_VAR

PROGRAM Main
VAR_EXTERNAL
    press1_speed : DINT;
    press1_speed_quality : S7Quality;
END_VAR
VAR
    shown AT %QD0 : DINT;
    good AT %QX4.0 : BOOL;
END_VAR
    shown := press1_speed;
    good := press1_speed_quality = S7Quality#Good;
END_PROGRAM
{CONFIG}"
    )
}

/// The point of `press1_speed`, a `DINT` at `DB10.DBD4`, that the connection reads.
const SPEED_POINT: &str =
    "[[connections.points]]\nvar = \"press1_speed\"\naddress = \"DB10.DBD4\"\n\
                           type = \"DINT\"\n";

/// The bytes of data block 10 whose `DBD4` is `speed`, as the CPU holds it: big-endian.
fn data_block(speed: i32) -> Vec<u8> {
    let mut bytes = vec![0; 12];
    bytes[4..8].copy_from_slice(&speed.to_be_bytes());
    bytes
}

/// `source` built with the connection `press1` to the stand-in `cpu`, which has the points that
/// `points` lists (the text of their tables in an `s7.toml`), and allowed to reach it as
/// `[runtime.sockets] connect` would (specification 51 §3). The first scan starts its worker.
fn built(source: &str, cpu: &FakeCpu, points: &str) -> TestHarness {
    let port = cpu.port();
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, S7, source]).expect("the program builds");
    let entry = format!("127.0.0.1:{port}")
        .parse::<ConnectEntry>()
        .expect("a connect entry");
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(vec![entry], Vec::new()));
    let text = format!(
        "[[connections]]\nname = \"press1\"\nhost = \"127.0.0.1\"\nport = {port}\nslot = 1\n\
         cycle_ms = 10\ntimeout_ms = 500\nretry_ms = 100\n{points}"
    );
    let config = parse_s7_toml(&text).expect("an s7.toml");
    harness
        .runtime_mut()
        .start_s7_connections(&config)
        .expect("the connection starts");
    harness
}

/// `source` built as [`built`] does, without points, and scanned until its connection is open: the
/// block that a test then starts finds the CPU there.
fn connected(source: &str, cpu: &FakeCpu) -> TestHarness {
    let mut harness = built(source, cpu, "");
    scan_until(&mut harness, "the connection", |harness| {
        harness
            .runtime()
            .s7_status()
            .iter()
            .all(|link| link.state == LinkKind::Connected)
    });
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

/// Whether the output `path` of the program holds the boolean `expected`.
fn holds(harness: &TestHarness, path: &str, expected: bool) -> bool {
    harness.get_output(path) == Some(Value::Bool(expected))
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

/// The report of a replay of `trace` in a build of `source`, which reaches no CPU: no connection
/// is registered and no address allowed.
fn replayed(source: &str, trace: &Trace) -> ReplayReport {
    let mut replayer =
        TestHarness::from_sources(&[ALARM, COMM, S7, source]).expect("the program builds");
    replayer
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay")
}

/// Specification 51 §12 items 1, 2 and 4, worked by hand. Data block 10 holds 0, 1, 2, ... 15, and
/// the get reads 4 bytes at `DB10.DBB4`, which are 4, 5, 6 and 7, into `Buf`, which starts 1, 2, 3,
/// 4, 5, 6, 7, 8. In the cycle that the answer reaches the program the runtime writes, in this
/// order: the 4 bytes into the variable that `Data` names, `P1.Buf`, at the offset 0 (a change of
/// kind 8), then the outputs whose value it changes: `Busy` from TRUE, which the block's own call
/// set at the rising edge, to FALSE, `Done` to TRUE and `Received` to 4 (a change of kind 1 each,
/// in the order of §12 item 1). `Error`, `ErrorID` and `LastError` are written with the value they
/// hold, so nothing is kept of them, and the cycle after has the one change `Done` to FALSE, when
/// the runtime clears the answer that the program has called the block with (§6 item 5). The
/// output image of the answer's cycle is `done` alone, with 4 bytes counted; the last cycle's is
/// `got` 4 and `mix` the 4 bytes over `5 6 7 8`. The replay, which has no CPU, no allow list and no
/// connection, gives the same outputs in every cycle. Catches the bytes not recorded or recorded
/// after the outputs, or by another variable or at another offset; an output recorded at every
/// write (`Error` and the rest in every cycle) or one that is missing; a source other than a link;
/// the changes of a cycle in another cycle; and a replay that skips the bytes (`mix` stays `1 2 3 4
/// 5 6 7 8`) or an output (`busy` stays TRUE, `got` stays 0).
#[test]
fn a_get_is_recorded_by_its_bytes_and_the_outputs_it_changed_and_replays_without_the_cpu() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &(0..16).collect::<Vec<u8>>());
    let source = get_program("DB10.DBB4");
    let mut harness = connected(&source, &cpu);
    harness
        .try_set_input("P1.push", Value::Bool(true))
        .expect("Req");
    let mut over = false;
    let trace = recording(&mut harness, |harness| {
        over = over || holds(harness, "P1.g.Done", true);
        !over
    });
    assert!(over, "the request came to its end within the recording");

    let all = changes(&trace);
    let arrived = all
        .iter()
        .find_map(|(cycle, change)| {
            matches!(change.kind, ChangeKind::PartWrite { .. }).then_some(*cycle)
        })
        .expect("the bytes into Data are recorded");
    assert!(arrived + 1 < trace.cycles.len(), "the cycle after is there");
    let expected = vec![
        (arrived, part_write("P1.Buf", &[4, 5, 6, 7])),
        (arrived, variable_write("P1.g.Busy", "BOOL", &[0])),
        (arrived, variable_write("P1.g.Done", "BOOL", &[1])),
        (
            arrived,
            variable_write("P1.g.Received", "UDINT", &[4, 0, 0, 0]),
        ),
        (arrived + 1, variable_write("P1.g.Done", "BOOL", &[0])),
    ];
    assert_eq!(all, expected);

    assert_eq!(
        trace.cycles[arrived].outputs[..8],
        [0b001, 0, 0, 0, 4, 0, 0, 0],
        "done alone, and the 4 bytes counted"
    );
    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(
        last.outputs[..16],
        [0, 0, 0, 0, 4, 0, 0, 0, 4, 5, 6, 7, 5, 6, 7, 8],
        "the bits, got and mix"
    );

    // The CPU is gone before the replay: nothing of it is needed.
    drop(cpu);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// Specification 51 §12 item 1, §7 and §6 items 4 and 5. Data block 99 is not in the CPU, so the
/// get fails with `NoSuchObject`, 13, and the words `DB99.DBB0: object does not exist (item error
/// 0x0A)` (§7 items 1 and 2), and the block's outputs change in the cycle that the failure
/// reaches the program, in the order of §12 item 1: `Busy` from TRUE to FALSE, `Error` to TRUE,
/// `ErrorID` to `NoSuchObject` and `LastError` to the text. `Done` and `Received` are written with
/// the value they hold or not at all, so the trace keeps nothing of them, and there are no bytes
/// to put into `Data`. The cycle after has the one change `Error` to FALSE, when the runtime clears
/// the answer. The output image of the failure's cycle has `failed` alone (byte 0 is `0b100`), and
/// the last cycle's has nothing: `Buf` is as it was. The replay gives the same outputs in every
/// cycle. Catches the failure's outputs not recorded, the text or the cause in another variable, an
/// output written with the value it holds recorded, a change of kind 8 for a request that put
/// nothing into `Data`, and a replay that leaves `Error` FALSE.
#[test]
fn a_refused_get_is_recorded_by_the_outputs_it_changed_and_replays() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &(0..16).collect::<Vec<u8>>());
    let source = get_program("DB99.DBB0");
    let mut harness = connected(&source, &cpu);
    harness
        .try_set_input("P1.push", Value::Bool(true))
        .expect("Req");
    let mut over = false;
    let trace = recording(&mut harness, |harness| {
        over = over || holds(harness, "P1.g.Error", true);
        !over
    });
    assert!(over, "the request failed within the recording");

    let all = changes(&trace);
    let paths: Vec<&str> = all.iter().map(|(_, change)| path_of(change)).collect();
    assert_eq!(
        paths,
        [
            "P1.g.Busy",
            "P1.g.Error",
            "P1.g.ErrorID",
            "P1.g.LastError",
            "P1.g.Error"
        ]
    );
    let failed = all[0].0;
    assert!(
        all[..4].iter().all(|(cycle, _)| *cycle == failed),
        "one cycle: {all:?}"
    );
    assert_eq!(all[4].0, failed + 1, "the answer is cleared a cycle later");
    assert!(all
        .iter()
        .all(|(_, change)| change.source == ChangeSource::Link));
    assert_eq!(value_of(&all, "P1.g.Busy"), [0]);
    assert_eq!(all[1].1, variable_write("P1.g.Error", "BOOL", &[1]));
    assert_eq!(all[4].1, variable_write("P1.g.Error", "BOOL", &[0]));
    // An enumeration's width is its base type's, the cause 13 is the first byte, little-endian.
    let cause = value_of(&all, "P1.g.ErrorID");
    assert_eq!(cause[0], 13, "NoSuchObject");
    assert!(cause[1..].iter().all(|byte| *byte == 0), "{cause:?}");
    let words = value_of(&all, "P1.g.LastError");
    let needle = b"DB99.DBB0: object does not exist (item error 0x0A)";
    assert!(
        words.windows(needle.len()).any(|window| window == needle),
        "the text names the address and the item error: {words:?}"
    );

    assert_eq!(
        trace.cycles[failed].outputs[0], 0b100,
        "failed alone is TRUE in the failure's cycle"
    );
    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(
        last.outputs[..16],
        [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8],
        "nothing is shown, and Buf is as it was"
    );

    drop(cpu);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// Specification 51 §12 items 1 and 4, and §6 item 5. The put writes the first 2 bytes of `Src`,
/// 11 and 22 in hexadecimal, to `DB10.DBB8`. In the cycle that the CPU's answer reaches the
/// program the runtime writes `Busy` to FALSE and `Done` to TRUE, in this order (a change of kind
/// 1 each), and the cycle after has `Done` to FALSE; a put has no `Received` and puts no byte into
/// `Data`, so there is no change of kind 8 and no other change. The CPU holds 11 and 22 at bytes 8
/// and 9, and byte 10 keeps its value. The replay, which has no CPU, gives the same outputs in
/// every cycle. Catches an output of a put missing or in another order, a `Received` written for
/// a block that has none, a change of kind 8 for a request that brought no bytes, and a replay
/// that leaves `busy` TRUE.
#[test]
fn a_put_is_recorded_by_the_outputs_it_changed_and_replays() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &(0..16).collect::<Vec<u8>>());
    let source = put_program();
    let mut harness = connected(&source, &cpu);
    harness
        .try_set_input("P1.push", Value::Bool(true))
        .expect("Req");
    let mut over = false;
    let trace = recording(&mut harness, |harness| {
        over = over || holds(harness, "P1.w.Done", true);
        !over
    });
    assert!(over, "the request came to its end within the recording");
    assert_eq!(cpu.get(DATA_BLOCK, 10)[8..11], [0x11, 0x22, 10]);

    let all = changes(&trace);
    let arrived = all.first().expect("changes are recorded").0;
    assert!(arrived + 1 < trace.cycles.len(), "the cycle after is there");
    let expected = vec![
        (arrived, variable_write("P1.w.Busy", "BOOL", &[0])),
        (arrived, variable_write("P1.w.Done", "BOOL", &[1])),
        (arrived + 1, variable_write("P1.w.Done", "BOOL", &[0])),
    ];
    assert_eq!(all, expected);

    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(last.outputs[0], 0, "the answer is cleared");

    drop(cpu);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// Specification 51 §12 item 3 and §5 items 3 and 5. The point `press1_speed` reads the `DINT` 1234
/// (the bytes `00 00 04 D2` in the CPU, `D2 04 00 00` in the variable) and later 99 (`00 00 00 63`
/// and `63 00 00 00`), which the test sets after 6 scans that hold 1234. The runtime writes the
/// value into the global every scan, but the trace keeps it only when it changes what the global
/// holds: so the global has two writes in the whole recording, 1234 and 99, whatever the number of
/// scans between them, and `press1_speed_quality` has one, from `Stale` to `Good` (its first byte
/// 1, the rest of its width 0), in the cycle of the first value, before it: the runtime writes the
/// quality first. Their paths are the globals' names, their sources links. The replay, which
/// registers no connection, gives the same outputs in every cycle, and the last cycle's are `shown`
/// 99 and `good`. Catches a value or a quality that is not recorded, a global recorded at every
/// scan (the value 1234 more than once), a value recorded before the quality of its cycle, and a
/// replay that leaves the program on `Stale` or on the old value.
#[test]
fn a_points_value_and_quality_are_recorded_when_they_change_and_replay() {
    let cpu = FakeCpu::start(Behaviour::default());
    cpu.set(DATA_BLOCK, 10, &data_block(1234));
    let source = point_program();
    let mut harness = built(&source, &cpu, SPEED_POINT);

    let mut calm = 0;
    let trace = recording(&mut harness, |harness| {
        if harness.get_output("P1.shown") == Some(Value::DInt(1234)) {
            calm += 1;
            if calm == 6 {
                cpu.set(DATA_BLOCK, 10, &data_block(99));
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
        .filter(|(_, change)| path_of(change) == "press1_speed")
        .cloned()
        .collect();
    let values: Vec<Change> = speeds.iter().map(|(_, change)| change.clone()).collect();
    assert_eq!(
        values,
        [
            variable_write("press1_speed", "DINT", &[0xD2, 0x04, 0x00, 0x00]),
            variable_write("press1_speed", "DINT", &[99, 0, 0, 0]),
        ]
    );
    let qualities: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, (_, change))| path_of(change) == "press1_speed_quality")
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
    assert!(type_name.ends_with("S7Quality"), "{type_name}");
    assert_eq!(value[0], 1, "Good");
    assert!(value[1..].iter().all(|byte| *byte == 0), "{value:?}");
    assert_eq!(*cycle, speeds[0].0, "the quality is Good with the value");
    let first_value = all
        .iter()
        .position(|(_, change)| path_of(change) == "press1_speed")
        .expect("a value");
    assert!(qualities[0] < first_value, "the quality comes first");

    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(last.outputs[..5], [99, 0, 0, 0, 1], "shown, then good");

    drop(cpu);
    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}
