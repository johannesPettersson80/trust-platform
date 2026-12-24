//! A recording of the runtime's writes into the program's `Comm.TcpClient` blocks (specification
//! 49 §11) and into its `Comm.Link` blocks (specification 42 §4 item 10), and its replay without a
//! network and without the links.

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::native::memory::Place;
use trust_runtime_core::sockets::buffer::Buffer;
use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, Trace};

use super::super::super::compiled::trace::{ended_trace, record_cycles};
use super::super::written::buffer_variable;
use super::{ALARM, COMM};
use crate::harness::TestHarness;
use crate::value::{Duration as PlcTime, Value};

/// The task that runs `Main` as `P1`, every 10 ms, which a replay activates as the trace did.
pub(super) const CONFIG: &str = "
CONFIGURATION Plant
RESOURCE Probe ON PLC
    TASK Fast (INTERVAL := T#10ms, PRIORITY := 1);
    PROGRAM P1 WITH Fast : Main;
END_RESOURCE
END_CONFIGURATION
";

/// The scans of a recording below: room for the bytes to arrive at the network's own pace.
pub(super) const RECORDED: u64 = 400;

/// The type of every buffer below, as the image names an anonymous array (IEC 61131-3 Table 11).
const BUFFER_TYPE: &str = "ARRAY[0..3] OF BYTE";

/// The bytes each peer of [`four_buffers`] sends its block, in the blocks' order.
const PAYLOADS: [[u8; 4]; 4] = [
    [0x11, 0x12, 0x13, 0x14],
    [0x21, 0x22, 0x23, 0x24],
    [0x31, 0x32, 0x33, 0x34],
    [0x41, 0x42, 0x43, 0x44],
];

/// The variables the buffers of [`four_buffers`] name, as the debugger names them, in the blocks'
/// order.
const BUFFERS: [&str; 4] = ["P1.Rx", "P1.F.Data", "P1.Rows[2]", "P1.Raw"];

/// A program of 4 clients, `c1` to `c4`, each connecting to its own port of `ports`, whose
/// buffers are the places of specification 49 §11's examples: a variable, a structure's member and
/// an element of an array of arrays; and an array located in the markers, which lies in its own
/// place, tied to its address, as every located variable does (specification 44 §12.2). It counts
/// in `seen` the bytes it received and copies its 4 buffers to `mix`, so that its outputs show
/// what it got.
fn four_buffers(ports: &[u16]) -> String {
    let [p1, p2, p3, p4] = ports else {
        panic!("4 ports, not {ports:?}");
    };
    format!(
        "
TYPE
    Frame : STRUCT
        Data : ARRAY[0..3] OF BYTE;
    END_STRUCT;
END_TYPE
PROGRAM Main
VAR
    c1 : Comm.TcpClient;
    c2 : Comm.TcpClient;
    c3 : Comm.TcpClient;
    c4 : Comm.TcpClient;
    Rx : ARRAY[0..3] OF BYTE;
    F : Frame;
    Rows : ARRAY[1..3] OF ARRAY[0..3] OF BYTE;
    Raw AT %MB0 : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
    i : INT;
    seen AT %QD0 : UDINT;
    mix AT %QB4 : ARRAY[0..15] OF BYTE;
END_VAR
    c1(Enable := TRUE, Host := '127.0.0.1', Port := {p1}, RxBuffer := Rx, TxBuffer := Tx);
    c2(Enable := TRUE, Host := '127.0.0.1', Port := {p2}, RxBuffer := F.Data, TxBuffer := Tx);
    c3(Enable := TRUE, Host := '127.0.0.1', Port := {p3}, RxBuffer := Rows[2], TxBuffer := Tx);
    c4(Enable := TRUE, Host := '127.0.0.1', Port := {p4}, RxBuffer := Raw, TxBuffer := Tx);
    seen := seen + c1.Received + c2.Received + c3.Received + c4.Received;
    FOR i := 0 TO 3 DO
        mix[i] := Rx[i];
        mix[4 + i] := F.Data[i];
        mix[8 + i] := Rows[2][i];
        mix[12 + i] := Raw[i];
    END_FOR;
END_PROGRAM
{CONFIG}"
    )
}

/// A program of one client connecting to the port of `ports`, whose buffer is `A` until it counted
/// 4 bytes and `B` from then on. It copies both to `mix`.
fn rebinding(ports: &[u16]) -> String {
    let [port] = ports else {
        panic!("1 port, not {ports:?}");
    };
    format!(
        "
PROGRAM Main
VAR
    c1 : Comm.TcpClient;
    A : ARRAY[0..3] OF BYTE;
    B : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
    i : INT;
    seen AT %QD0 : UDINT;
    mix AT %QB4 : ARRAY[0..7] OF BYTE;
END_VAR
    IF seen < 4 THEN
        c1(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := A, TxBuffer := Tx);
    ELSE
        c1(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := B, TxBuffer := Tx);
    END_IF;
    seen := seen + c1.Received;
    FOR i := 0 TO 3 DO
        mix[i] := A[i];
        mix[4 + i] := B[i];
    END_FOR;
END_PROGRAM
{CONFIG}"
    )
}

/// A program of one client connecting to the port of `ports` and two `Comm.Link` blocks: `l1`
/// shows the client's link, `l2` names a link no runtime has. It copies what they show to its
/// outputs.
fn two_links(ports: &[u16]) -> String {
    let [port] = ports else {
        panic!("1 port, not {ports:?}");
    };
    format!(
        "
PROGRAM Main
VAR
    c1 : Comm.TcpClient;
    Rx : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
    l1 : Comm.Link;
    l2 : Comm.Link;
    up AT %QX0.0 : BOOL;
    known AT %QX0.1 : BOOL;
    exchanges AT %QD4 : UDINT;
    waited AT %QD8 : DWORD;
END_VAR
    c1(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := Rx, TxBuffer := Tx);
    l1(Name := 'tcp:P1.c1');
    l2(Name := 'tcp:P1.c9');
    up := l1.Connected;
    known := l2.Known;
    exchanges := l1.Exchanges;
    waited := TIME_TO_DWORD(l2.StateTime);
END_PROGRAM
{CONFIG}"
    )
}

/// A program of one client connecting to the port of `ports`, which lies with its buffers in the
/// `VAR_STAT` of a method of the block `P1.c1`, whose type is in a namespace.
fn in_a_method(ports: &[u16]) -> String {
    let [port] = ports else {
        panic!("1 port, not {ports:?}");
    };
    format!(
        "
NAMESPACE Cell
FUNCTION_BLOCK Station
VAR_OUTPUT
    Connected : BOOL;
    Count : UDINT;
    Bytes : ARRAY[0..3] OF BYTE;
END_VAR
METHOD PUBLIC Run
VAR_STAT
    Line : Comm.TcpClient;
    Rx : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
END_VAR
    Line(Enable := TRUE, Host := '127.0.0.1', Port := {port}, RxBuffer := Rx, TxBuffer := Tx);
    Connected := Line.Connected;
    Count := Count + Line.Received;
    Bytes := Rx;
END_METHOD
END_FUNCTION_BLOCK
END_NAMESPACE
PROGRAM Main
VAR
    c1 : Cell.Station;
    seen AT %QD0 : UDINT;
    mix AT %QB4 : ARRAY[0..3] OF BYTE;
END_VAR
    c1.Run();
    seen := c1.Count;
    mix := c1.Bytes;
END_PROGRAM
{CONFIG}"
    )
}

/// `count` listeners on loopback ports the system chose, and their ports.
fn listeners(count: usize) -> (Vec<TcpListener>, Vec<u16>) {
    let listeners: Vec<TcpListener> = (0..count)
        .map(|_| TcpListener::bind(("127.0.0.1", 0)).expect("a listener"))
        .collect();
    let ports = listeners
        .iter()
        .map(|listener| listener.local_addr().expect("its address").port())
        .collect();
    (listeners, ports)
}

/// `source` built, allowed to connect to `ports`, and scanned until its blocks `P1.c1` onwards,
/// one for each of `listeners`, are connected: the harness, and each block's connection as its
/// listener took it, in the blocks' order.
fn connected(
    source: &str,
    listeners: &[TcpListener],
    ports: &[u16],
) -> (TestHarness, Vec<TcpStream>) {
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    let allowed = ports
        .iter()
        .map(|port| {
            format!("127.0.0.1:{port}")
                .parse::<ConnectEntry>()
                .expect("a connect entry")
        })
        .collect();
    harness
        .runtime_mut()
        .set_socket_allow_list(SocketAllowList::new(allowed, Vec::new()));
    let until = Instant::now() + Duration::from_secs(10);
    while !(1..=listeners.len()).all(|block| {
        harness.get_output(&format!("P1.c{block}.Connected")) == Some(Value::Bool(true))
    }) {
        assert!(Instant::now() < until, "every block connected within 10 s");
        thread::sleep(Duration::from_millis(5));
        scan(&mut harness);
    }
    // The system took each connection as it opened, so its listener hands it over at once.
    let peers = listeners
        .iter()
        .map(|listener| listener.accept().expect("the block's connection").0)
        .collect();
    (harness, peers)
}

/// One scan, 10 ms after the last, which must not fault.
pub(super) fn scan(harness: &mut TestHarness) {
    harness.advance_time(PlcTime::from_millis(10));
    let result = harness.cycle();
    assert!(
        result.errors.is_empty(),
        "the scan faulted: {:?}",
        result.errors
    );
}

/// The bytes the program counted in `seen`.
fn seen(harness: &TestHarness) -> u32 {
    match harness.get_output("P1.seen") {
        Some(Value::UDInt(seen)) => seen,
        other => panic!("P1.seen is {other:?}"),
    }
}

/// The recording of [`RECORDED`] scans of `harness`, `step` called before each with its index: it
/// says whether the scan waits for the network, and a scan that waits comes 25 ms of real time
/// after the call, the others at once.
pub(super) fn recording(
    harness: &mut TestHarness,
    mut step: impl FnMut(&TestHarness, u64) -> bool,
) -> Trace {
    let traces = record_cycles(harness.runtime_mut(), RECORDED);
    for index in 0..RECORDED {
        if step(harness, index) {
            thread::sleep(Duration::from_millis(25));
        }
        scan(harness);
    }
    ended_trace(&traces)
}

/// Each change of `trace`, with the index of its cycle.
pub(super) fn changes(trace: &Trace) -> Vec<(usize, Change)> {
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

/// The runtime's write of `count` into the `Received` of the block `block`.
fn received(block: &str, count: u32) -> Change {
    Change {
        source: ChangeSource::Link,
        kind: ChangeKind::VariableWrite {
            path: format!("P1.{block}.Received"),
            type_name: "UDINT".into(),
            value: count.to_le_bytes().to_vec(),
        },
    }
}

/// The report of a replay of `trace` in a build of `source` that may connect nowhere.
pub(super) fn replayed(
    source: &str,
    trace: &Trace,
) -> trust_runtime_services::simulator_replay::ReplayReport {
    let mut replayer =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    replayer
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay")
}

#[test]
fn a_recording_keeps_the_bytes_a_block_received_by_their_variable_and_the_outputs_it_changed() {
    // Specification 49 §11: the runtime's writes into a block are changes of the cycle they
    // precede, from a link. The bytes it writes into `RxBuffer` are one write of part of the
    // variable that the block's reference names, as the debugger names it, with its type's name,
    // at the offset 0; each output whose value it changes is a variable's write, and an output it
    // writes with the value it holds is kept nowhere. A replay has no network and writes them back
    // at their cycles. Worked by hand from §4: each block connected before the recording, so only
    // `Received` changes, to 4 in the scan its 4 bytes arrive, after them, and to 0 in the next
    // (§4 item 3: "0 when none had arrived"); the blocks are written in the program's order.
    // `seen` then counts 16 and `mix` holds the 4 payloads, and the replay, which connects to
    // nothing, gives the same outputs in every cycle. Catches the bytes not recorded, or recorded
    // by another variable that starts where the buffer does, the structure `P1.F` of `P1.F.Data`;
    // every output recorded at every write (`Connected` and the rest of each block's outputs in
    // every cycle); a scan's changes recorded in another order; an output recorded under another
    // output's name; a source other than a link; and a replay that skips the bytes (`mix`
    // differs) or the outputs (`seen` differs).
    let (listeners, ports) = listeners(4);
    let source = four_buffers(&ports);
    let (mut harness, mut peers) = connected(&source, &listeners, &ports);
    let trace = recording(&mut harness, |harness, index| {
        if index == 0 {
            for (peer, payload) in peers.iter_mut().zip(PAYLOADS) {
                peer.write_all(&payload).expect("the peer sends");
            }
        }
        seen(harness) < 16
    });
    assert_eq!(
        seen(&harness),
        16,
        "the 16 bytes arrived within the recording"
    );

    let all = changes(&trace);
    let mut expected = Vec::new();
    for (block, (buffer, payload)) in ["c1", "c2", "c3", "c4"]
        .into_iter()
        .zip(BUFFERS.into_iter().zip(PAYLOADS))
    {
        let arrived = all
            .iter()
            .find(|(_, change)| {
                matches!(&change.kind, ChangeKind::PartWrite { path, .. } if path == buffer)
            })
            .map(|(cycle, _)| *cycle)
            .unwrap_or_else(|| panic!("the bytes into {buffer} are recorded: {all:?}"));
        expected.push(((arrived, block, 0), part_write(buffer, &payload)));
        expected.push(((arrived, block, 1), received(block, 4)));
        expected.push(((arrived + 1, block, 0), received(block, 0)));
    }
    expected.sort_by_key(|(order, _)| *order);
    let expected: Vec<(usize, Change)> = expected
        .into_iter()
        .map(|((cycle, _, _), change)| (cycle, change))
        .collect();
    assert_eq!(all, expected);

    let last = trace.cycles.last().expect("recorded cycles");
    let mut outputs = vec![16, 0, 0, 0];
    outputs.extend(PAYLOADS.concat());
    assert_eq!(last.outputs[..20], outputs[..], "seen, then mix");

    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_buffer_the_program_binds_anew_is_recorded_by_its_new_variable() {
    // Specification 49 §11: the bytes are recorded by the variable that the block's reference
    // names, and §4 item 1: the runtime acts on the block as its last call left it. The program
    // binds `A` until it counted the first 4 bytes and `B` from the next scan on; the peer sends
    // its second 4 bytes only after that scan. Worked by hand: the trace's writes of part of a
    // variable are the first bytes into `P1.A` and the second into `P1.B`, and a replay gives the
    // same outputs. Catches a variable found once for a block and kept after its buffer moved
    // (the second bytes recorded into `P1.A`, and a replay that differs from the recording).
    const FIRST: [u8; 4] = [0x51, 0x52, 0x53, 0x54];
    const SECOND: [u8; 4] = [0x61, 0x62, 0x63, 0x64];
    let (listeners, ports) = listeners(1);
    let source = rebinding(&ports);
    let (mut harness, mut peers) = connected(&source, &listeners, &ports);
    let mut bound_anew = false;
    let mut sent_second = false;
    let trace = recording(&mut harness, |harness, index| {
        if index == 0 {
            peers[0].write_all(&FIRST).expect("the peer sends");
            return true;
        }
        if seen(harness) < 4 {
            return true;
        }
        // The scan after the first bytes arrived is the program's first call with `B`.
        if !bound_anew {
            bound_anew = true;
            return false;
        }
        if !sent_second {
            sent_second = true;
            peers[0].write_all(&SECOND).expect("the peer sends");
        }
        seen(harness) < 8
    });
    assert_eq!(
        seen(&harness),
        8,
        "the 8 bytes arrived within the recording"
    );

    let part_writes: Vec<(String, Vec<u8>)> = changes(&trace)
        .into_iter()
        .filter_map(|(_, change)| match change.kind {
            ChangeKind::PartWrite { path, bytes, .. } => Some((path, bytes)),
            _ => None,
        })
        .collect();
    assert_eq!(
        part_writes,
        [
            ("P1.A".to_string(), FIRST.to_vec()),
            ("P1.B".to_string(), SECOND.to_vec())
        ]
    );

    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_block_in_a_methods_static_variables_is_served_and_its_buffer_recorded() {
    // Specification 44 §5.7: a method's `VAR_STAT` lies in each instance of its block, so a client there is
    // one of the program's blocks, and specification 49 §11: its buffer's bytes are recorded by the
    // variable's path. Worked by hand: the client connects, its 4 bytes are recorded once, by the path
    // that holds the method's name in the image, and the replay finds that path again, so its outputs are
    // the recording's in every cycle. Catches a client that never connects because no walk of the program
    // finds it, and bytes that the trace leaves out or that a replay cannot place (checklist G884).
    const PAYLOAD: [u8; 4] = [0x71, 0x72, 0x73, 0x74];
    let (listeners, ports) = listeners(1);
    let source = in_a_method(&ports);
    let (mut harness, mut peers) = connected(&source, &listeners, &ports);
    let trace = recording(&mut harness, |harness, index| {
        if index == 0 {
            peers[0].write_all(&PAYLOAD).expect("the peer sends");
        }
        seen(harness) < 4
    });
    assert_eq!(
        seen(&harness),
        4,
        "the 4 bytes arrived within the recording"
    );
    let written: Vec<Change> = changes(&trace)
        .into_iter()
        .map(|(_, change)| change)
        .filter(|change| matches!(change.kind, ChangeKind::PartWrite { .. }))
        .collect();
    let buffer = "P1.c1.__STAT::Cell.Station::Run::Rx";
    assert_eq!(written, [part_write(buffer, &PAYLOAD)]);
    let last = trace.cycles.last().expect("recorded cycles");
    assert_eq!(last.outputs[..8], [4, 0, 0, 0, 0x71, 0x72, 0x73, 0x74]);

    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

/// A program whose variables start where others do: `One`, an array of one array of 4 bytes, where
/// its element starts, and the members of a `STRUCT OVERLAP`, which share their bytes
/// (specification 44 §6.2): `S.Head`, 2 bytes, `S.Pairs`, 2 `WORD`s, and `S.Raw`, 4 bytes.
const SHARED_PLACES: &str = "
TYPE Shared : STRUCT OVERLAP
    Head AT %B0 : ARRAY[0..1] OF BYTE;
    Pairs AT %B0 : ARRAY[0..1] OF WORD;
    Raw AT %B0 : ARRAY[0..3] OF BYTE;
END_STRUCT
END_TYPE
PROGRAM Main
VAR
    One : ARRAY[0..0] OF ARRAY[0..3] OF BYTE;
    S : Shared;
END_VAR
END_PROGRAM
";

#[test]
fn a_buffer_names_the_array_of_bytes_that_starts_where_it_points_and_holds_its_extent() {
    // Specification 49 §11: the bytes are recorded by "the array of bytes that starts where the
    // reference points and holds its extent". Worked by hand for places that several variables
    // share: the 4 bytes at `One`'s place name `P1.One[0]`, as `One` is an array of arrays; the 4
    // bytes at `S`'s place name `P1.S.Raw`, as `S` is a structure, `S.Pairs` an array of `WORD`s
    // and `S.Head` 2 bytes long; the 2 bytes there name `P1.S.Head`. Catches a variable taken that
    // is not an array (`P1.S`), whose elements are not bytes (`P1.One`, `P1.S.Pairs`), or that
    // holds another number of bytes (`P1.S.Head` for the 4 bytes).
    let harness = TestHarness::from_sources(&[&format!("{SHARED_PLACES}{CONFIG}")])
        .expect("the program builds");
    let named = |path: &str, len: usize| {
        harness.runtime().with_program_view(|program| {
            let at = program.locate(path).expect("the variable");
            let Place::Area { area, offset } = at.place else {
                panic!("{path} lies in an area: {at:?}");
            };
            let offset = usize::try_from(offset).expect("an offset");
            buffer_variable(program, Buffer { area, offset, len })
                .map(|(path, type_name)| (path.to_string(), type_name.to_string()))
        })
    };
    let array =
        |path: &str, last: u8| Some((path.to_string(), format!("ARRAY[0..{last}] OF BYTE")));
    assert_eq!(named("P1.One", 4), array("P1.One[0]", 3));
    assert_eq!(named("P1.S", 4), array("P1.S.Raw", 3));
    assert_eq!(named("P1.S", 2), array("P1.S.Head", 1));
}

/// The bytes the write of `path` among `changes` gave the variable.
fn written_value<'a>(changes: &'a [Change], path: &str) -> &'a [u8] {
    changes
        .iter()
        .find_map(|change| match &change.kind {
            ChangeKind::VariableWrite {
                path: written,
                value,
                ..
            } if written == path => Some(value.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a write of {path} among {changes:?}"))
}

#[test]
fn a_recording_keeps_the_link_outputs_the_runtime_changed_and_a_replay_fills_no_link() {
    // Specification 42 §4 item 10 (and specification 49 §11): the runtime's writes into the
    // `Comm.Link` blocks are changes of the cycle they precede, from a link; each output whose
    // value it changes is a variable's write, and an output it writes with the value it holds is
    // kept nowhere. A replay writes them back and fills no block itself. Worked by hand from §4:
    // `l1` shows the client's link, connected before the recording, so in each scan only its
    // `StateTime`, 10 ms longer, and its `Exchanges`, one more (item 8), change, and its `Detail`
    // when the time it has been open, in words, changes; `l2` names no link, so only its
    // `StateTime` and `LastGoodAge` change, each 10 ms longer (item 3), a `TIME` counting
    // nanoseconds (specification 44 §6.2). The replay, which runs none of the links, gives the
    // same outputs in every cycle. Catches the blocks' writes not recorded; every output recorded
    // at every write (`State`, `Known` and the rest in every cycle); an output's path not as the
    // debugger names it; and a replay that fills the blocks itself (`l1` reads `Unknown`).
    let (listeners, ports) = listeners(1);
    let source = two_links(&ports);
    // The client's connection stays open while the peer holds it.
    let (mut harness, _peers) = connected(&source, &listeners, &ports);
    let trace = recording(&mut harness, |_, _| false);

    let mut exchanges = Vec::new();
    let mut waited = Vec::new();
    for (index, cycle) in trace.cycles.iter().enumerate() {
        assert!(
            cycle
                .changes
                .iter()
                .all(|change| change.source == ChangeSource::Link),
            "cycle {index}: {:?}",
            cycle.changes
        );
        let paths: Vec<&str> = cycle
            .changes
            .iter()
            .filter_map(|change| match &change.kind {
                ChangeKind::VariableWrite { path, .. } => Some(path.as_str()),
                _ => None,
            })
            .filter(|path| *path != "P1.l1.Detail")
            .collect();
        assert_eq!(
            paths,
            [
                "P1.l1.StateTime",
                "P1.l1.Exchanges",
                "P1.l2.StateTime",
                "P1.l2.LastGoodAge"
            ],
            "cycle {index}: {:?}",
            cycle.changes
        );
        let count = written_value(&cycle.changes, "P1.l1.Exchanges");
        exchanges.push(u32::from_le_bytes(count.try_into().expect("a UDINT")));
        let age = written_value(&cycle.changes, "P1.l2.StateTime");
        waited.push(i64::from_le_bytes(age.try_into().expect("a TIME")));
    }
    assert!(
        exchanges.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "{exchanges:?}"
    );
    assert!(
        waited
            .windows(2)
            .all(|pair| pair[1] - pair[0] == 10_000_000),
        "{waited:?}"
    );

    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}
