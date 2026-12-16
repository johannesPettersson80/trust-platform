//! A recording of the runtime's writes into the program's `Comm.UdpSocket` blocks (specification 49
//! §11, §6 item 2), and its replay, which has no network: the program gets the datagrams' bytes
//! and outputs again in the scans it got them, and its sends go nowhere.
//!
//! The socket opens on a port the network chooses (`LocalPort` 0, §3 item 3), and takes datagrams
//! from the test's own socket, which `connect` allows. The test holds that socket from its start to
//! its end, so no port is released and bound again, and no other socket can take it.

use std::collections::BTreeMap;
use std::net::{SocketAddr, UdpSocket};
use std::thread;
use std::time::{Duration, Instant};

use trust_runtime_core::sockets::{ConnectEntry, SocketAllowList};
use trust_runtime_core::trace::{encode, Change, ChangeKind, ChangeSource, Trace};
use trust_runtime_services::simulator_replay::ReplayReport;

use super::recording::{changes, recording, replayed, scan, CONFIG, RECORDED};
use super::{ALARM, COMM};
use crate::harness::TestHarness;
use crate::runtime::{new_traffic, SharedTraffic};
use crate::value::Value;

/// The type of the 4-byte buffers `Rx` below, as the image names an anonymous array (IEC 61131-3
/// Table 11).
const BUFFER_TYPE: &str = "ARRAY[0..3] OF BYTE";

/// A program of one socket on a port the network chooses, which takes the datagrams of its peer. It
/// counts in `seen` the bytes it received, in `taken` the datagrams (a write that shows a datagram
/// has a `FromPort`, an empty one too), and in `cut` the writes of a cut datagram, keeps the last
/// `FromPort` in `origin`, and copies its buffer to `mix`, so that its outputs show what it got.
const RECEIVING: &str = "
PROGRAM Main
VAR
    u : Comm.UdpSocket;
    Rx : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE;
    i : INT;
    seen AT %QD0 : UDINT;
    taken AT %QD4 : UDINT;
    origin AT %QD8 : UDINT;
    mix AT %QB12 : ARRAY[0..3] OF BYTE;
    cut AT %QD16 : UDINT;
END_VAR
    u(Enable := TRUE, LocalHost := '127.0.0.1', LocalPort := 0, RxBuffer := Rx, TxBuffer := Tx);
    seen := seen + u.Received;
    IF u.FromPort <> 0 THEN
        taken := taken + 1;
        origin := UINT_TO_UDINT(u.FromPort);
    END_IF;
    IF u.Truncated THEN
        cut := cut + 1;
    END_IF;
    FOR i := 0 TO 3 DO
        mix[i] := Rx[i];
    END_FOR;
END_PROGRAM
";

/// A program of one socket that answers each datagram it takes with the first 3 bytes of `Tx` to
/// `peer_port` of this computer, once: `ask` is TRUE in the scan that shows the datagram only. It
/// counts in `taken` the datagrams, in `finished` the writes that show `Done`, and in `failed` the
/// writes that show `Error`.
fn answering(peer_port: u16) -> String {
    format!(
        "
PROGRAM Main
VAR
    u : Comm.UdpSocket;
    Rx : ARRAY[0..3] OF BYTE;
    Tx : ARRAY[0..3] OF BYTE := [16#A1, 16#A2, 16#A3, 16#A4];
    ask : BOOL;
    taken AT %QD0 : UDINT;
    finished AT %QD4 : UDINT;
    failed AT %QD8 : UDINT;
END_VAR
    ask := FALSE;
    IF u.FromPort <> 0 THEN
        taken := taken + 1;
        ask := TRUE;
    END_IF;
    IF u.Done THEN
        finished := finished + 1;
    END_IF;
    IF u.Error THEN
        failed := failed + 1;
    END_IF;
    u(Enable := TRUE, LocalHost := '127.0.0.1', LocalPort := 0, RemoteHost := '127.0.0.1',
      RemotePort := {peer_port}, TxLength := 3, Send := ask, RxBuffer := Rx, TxBuffer := Tx);
END_PROGRAM
{CONFIG}"
    )
}

/// A socket of the test on a loopback port the system chose: the block takes datagrams from it and
/// sends to it. The test holds it until it ends.
struct Peer {
    socket: UdpSocket,
    port: u16,
}

impl Peer {
    fn new() -> Self {
        let socket = UdpSocket::bind(("127.0.0.1", 0)).expect("the test's socket");
        let port = socket.local_addr().expect("its address").port();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        Self { socket, port }
    }

    /// What `[runtime.sockets]` lets the program's socket reach: this socket, and nothing else.
    fn allowing(&self) -> SocketAllowList {
        let entry = format!("127.0.0.1:{}", self.port)
            .parse::<ConnectEntry>()
            .expect("a connect entry");
        SocketAllowList::new(vec![entry], Vec::new())
    }

    /// Sends `bytes` to `port` of this computer, as one datagram.
    fn send_to(&self, port: u16, bytes: &[u8]) {
        self.socket
            .send_to(bytes, ("127.0.0.1", port))
            .expect("the test's datagram");
    }

    /// The next datagram that arrives, within 10 s, and where it came from.
    fn receive(&self) -> (Vec<u8>, SocketAddr) {
        let mut buffer = [0u8; 64];
        let (count, from) = self.socket.recv_from(&mut buffer).expect("a datagram");
        (buffer[..count].to_vec(), from)
    }

    /// Whether no datagram arrives within 300 ms.
    fn hears_nothing(&self) -> bool {
        self.socket
            .set_read_timeout(Some(Duration::from_millis(300)))
            .expect("a read timeout");
        let mut buffer = [0u8; 64];
        let silent = self.socket.recv_from(&mut buffer).is_err();
        self.socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a read timeout");
        silent
    }
}

/// The port the network chose for the socket `P1.u`: where its link says it receives (§6 item 1).
fn chosen_port(traffic: &SharedTraffic) -> Option<u16> {
    let view = traffic.link_view("udp:P1.u")?;
    view.open.map(|(address, _)| address.port())
}

/// `source` built, allowed to reach `peer` only, and scanned until its socket `P1.u` is open and
/// every output shows what an open socket gives: the harness, and the port the network chose.
fn opened(source: &str, peer: &Peer) -> (TestHarness, u16) {
    let mut harness =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    harness.runtime_mut().set_socket_allow_list(peer.allowing());
    let traffic = new_traffic();
    harness.runtime_mut().set_socket_traffic(traffic.clone());
    let until = Instant::now() + Duration::from_secs(10);
    while harness.get_output("P1.u.Ready") != Some(Value::Bool(true)) {
        assert!(Instant::now() < until, "the socket opened within 10 s");
        thread::sleep(Duration::from_millis(5));
        scan(&mut harness);
    }
    // Some scans more, so that the recording starts with every output as the open socket gives it.
    for _ in 0..3 {
        scan(&mut harness);
    }
    let port = chosen_port(&traffic).expect("the link says where the socket receives");
    (harness, port)
}

/// The count that the program kept in its output `name`.
fn counter(harness: &TestHarness, name: &str) -> u32 {
    match harness.get_output(&format!("P1.{name}")) {
        Some(Value::UDInt(count)) => count,
        other => panic!("P1.{name} is {other:?}"),
    }
}

/// What a trace keeps of one change, as these tests compare it. A `STRING[80]` variable is its text
/// (specification 44 §6.2: a `u16` length, then up to 80 bytes), whatever bytes follow the text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Kept {
    /// A write of part of a variable (kind 8): its path, its type's name, the offset, the bytes.
    Part(String, String, u32, Vec<u8>),
    /// A write of a variable (kind 1): its path, its type's name, the bytes of its value.
    Value(String, String, Vec<u8>),
    /// A write of the `STRING[80]` variable `FromHost` (kind 1): its path and its text.
    Text(String, String),
}

fn kept(change: &Change) -> Kept {
    assert_eq!(
        change.source,
        ChangeSource::Link,
        "the runtime's write is a change from a link: {change:?}"
    );
    match &change.kind {
        ChangeKind::PartWrite {
            path,
            type_name,
            offset,
            bytes,
        } => Kept::Part(path.clone(), type_name.clone(), *offset, bytes.clone()),
        ChangeKind::VariableWrite { path, value, .. } if path.ends_with(".FromHost") => {
            assert_eq!(value.len(), 82, "a STRING[80] is a u16 and 80 bytes");
            let length = usize::from(u16::from_le_bytes([value[0], value[1]]));
            let text = String::from_utf8(value[2..2 + length].to_vec()).expect("a text");
            Kept::Text(path.clone(), text)
        }
        ChangeKind::VariableWrite {
            path,
            type_name,
            value,
        } => Kept::Value(path.clone(), type_name.clone(), value.clone()),
        other => panic!("a change that no write into a block makes: {other:?}"),
    }
}

/// The runtime's write of `bytes` into the buffer `P1.Rx`, from its first element.
fn bytes_into_rx(bytes: &[u8]) -> Kept {
    Kept::Part("P1.Rx".into(), BUFFER_TYPE.into(), 0, bytes.to_vec())
}

/// The runtime's write of `count` into the output `name` of the socket, a `UDINT`.
fn count_in(name: &str, count: u32) -> Kept {
    Kept::Value(
        format!("P1.u.{name}"),
        "UDINT".into(),
        count.to_le_bytes().to_vec(),
    )
}

/// The runtime's write of `on` into the output `name` of the socket, a `BOOL`.
fn flag(name: &str, on: bool) -> Kept {
    Kept::Value(format!("P1.u.{name}"), "BOOL".into(), vec![u8::from(on)])
}

/// The runtime's write of `text` into `FromHost`.
fn from_host(text: &str) -> Kept {
    Kept::Text("P1.u.FromHost".into(), text.into())
}

/// The runtime's write of `port` into `FromPort`, a `UINT`.
fn from_port(port: u16) -> Kept {
    Kept::Value(
        "P1.u.FromPort".into(),
        "UINT".into(),
        port.to_le_bytes().to_vec(),
    )
}

/// The report of a replay of `trace` in a build of `source` whose socket may reach `peer`: the
/// replay makes no connection, so what it may reach changes nothing, unless a replay sends.
fn replayed_with_a_peer(source: &str, trace: &Trace, peer: &Peer) -> ReplayReport {
    let mut replayer =
        TestHarness::from_sources(&[ALARM, COMM, source]).expect("the program builds");
    replayer
        .runtime_mut()
        .set_socket_allow_list(peer.allowing());
    replayer
        .runtime_mut()
        .replay_trace(&encode(trace))
        .expect("a replay")
}

/// The datagrams the first test sends, one after the other: 6 bytes for a buffer of 4, 2 bytes, and
/// none.
const DATAGRAMS: [&[u8]; 3] = [&[0x11, 0x12, 0x13, 0x14, 0x15, 0x16], &[0x21, 0x22], &[]];

#[test]
fn a_recording_keeps_a_datagrams_bytes_and_the_outputs_that_say_where_it_came_from() {
    // Specification 49 §11, for a `UdpSocket` (§6 item 2): the runtime's writes into the block are
    // changes of the cycle they precede, from a link. The bytes of a datagram, cut to `RxBuffer`,
    // are one write of part of the variable the buffer names, at the offset 0; a datagram without
    // bytes makes none. Each output whose value the runtime changes is a variable's write, and an
    // output it writes with the value it holds is kept nowhere. A replay has no network and writes
    // them back at their cycles.
    // Worked by hand: a socket on a port the network chooses, `Rx` of 4 bytes, and three datagrams
    // from a peer, sent one after the other, each when the scan after the one before it found no
    // datagram, so that each shows in a cycle of its own, followed by the cycle that finds none.
    //   1. 11 12 13 14 15 16: the cycle that takes it writes 11 12 13 14 into `P1.Rx`, and changes
    //      `Received` to 4, `Truncated` to TRUE, `FromHost` to 127.0.0.1 and `FromPort` to the
    //      peer's port; the next changes them back, to 0, FALSE, empty and 0;
    //   2. 21 22: writes 21 22, and `Rx` keeps 13 14 beyond them; `Received` becomes 2, `FromHost`
    //      and `FromPort` the peer's, and `Truncated`, FALSE already, is not written; the next
    //      changes `Received`, `FromHost` and `FromPort` back;
    //   3. no bytes: writes none and changes no `Received`, which is 0 already, so its cycle holds
    //      `FromHost` and `FromPort` alone; the next changes them back.
    // So 6 cycles hold changes, in 3 pairs of neighbours. The program ends with `seen` 4 + 2 + 0,
    // `taken` 3, `origin` the peer's port, `mix` 21 22 13 14 and `cut` 1, and a replay without a
    // network gives these outputs in every cycle. Catches the bytes not kept, or kept for the
    // whole buffer (the second datagram's write would hold 21 22 13 14), or for an empty datagram;
    // an output kept at every write (`Ready` in every cycle), left out (`Truncated`, `FromHost`,
    // `FromPort`), kept under another output's name, or kept from another source than a link; a
    // write that gives an output back its old value left out (the replay would count a datagram in
    // every scan after the first); and a replay that does not write the bytes back into `Rx` (`mix`
    // differs in the cycle that takes the first datagram).
    let peer = Peer::new();
    let source = format!("{RECEIVING}{CONFIG}");
    let (mut harness, port) = opened(&source, &peer);
    let mut sent = 0;
    let mut cleared = false;
    let trace = recording(&mut harness, |harness, _| {
        let taken = usize::try_from(counter(harness, "taken")).expect("a count");
        if taken < sent {
            // The datagram is on its way: the scan waits for the network.
            return true;
        }
        if sent == DATAGRAMS.len() {
            return false;
        }
        if sent > 0 && !cleared {
            // This scan finds no datagram, and writes the outputs without one.
            cleared = true;
            return false;
        }
        cleared = false;
        peer.send_to(port, DATAGRAMS[sent]);
        sent += 1;
        true
    });
    assert_eq!(
        counter(&harness, "taken"),
        3,
        "the 3 datagrams were taken within the recording"
    );

    let mut by_cycle: BTreeMap<usize, Vec<Kept>> = BTreeMap::new();
    for (cycle, change) in changes(&trace) {
        by_cycle.entry(cycle).or_default().push(kept(&change));
    }
    for cycle in by_cycle.values_mut() {
        cycle.sort();
    }
    let cycles: Vec<usize> = by_cycle.keys().copied().collect();
    assert_eq!(cycles.len(), 6, "changes in 6 cycles: {by_cycle:#?}");
    for pair in cycles.chunks(2) {
        assert_eq!(pair[1], pair[0] + 1, "the cycle that finds none follows");
    }
    let mut expected = vec![
        vec![
            bytes_into_rx(&[0x11, 0x12, 0x13, 0x14]),
            count_in("Received", 4),
            flag("Truncated", true),
            from_host("127.0.0.1"),
            from_port(peer.port),
        ],
        vec![
            count_in("Received", 0),
            flag("Truncated", false),
            from_host(""),
            from_port(0),
        ],
        vec![
            bytes_into_rx(&[0x21, 0x22]),
            count_in("Received", 2),
            from_host("127.0.0.1"),
            from_port(peer.port),
        ],
        vec![count_in("Received", 0), from_host(""), from_port(0)],
        vec![from_host("127.0.0.1"), from_port(peer.port)],
        vec![from_host(""), from_port(0)],
    ];
    for cycle in &mut expected {
        cycle.sort();
    }
    let actual: Vec<Vec<Kept>> = by_cycle.into_values().collect();
    assert_eq!(actual, expected);

    let last = trace.cycles.last().expect("recorded cycles");
    let mut outputs = Vec::new();
    outputs.extend(6u32.to_le_bytes());
    outputs.extend(3u32.to_le_bytes());
    outputs.extend(u32::from(peer.port).to_le_bytes());
    outputs.extend([0x21, 0x22, 0x13, 0x14]);
    outputs.extend(1u32.to_le_bytes());
    assert_eq!(
        last.outputs[..20],
        outputs[..],
        "seen, taken, origin, mix, cut"
    );

    let report = replayed(&source, &trace);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
}

#[test]
fn a_replay_gives_a_socket_that_answers_the_recorded_outputs_and_sends_nothing() {
    // Specification 49 §11: "A replay has no network: its sends go nowhere." The program answers
    // the datagram it takes with 3 bytes, A1 A2 A3, to the peer, which `connect` allows, and the
    // replay is of a build whose socket may reach the peer too, so that a replay that sends would
    // reach it. Worked by hand from §4 item 4: the one datagram is taken in one scan, `taken` 1; the
    // runtime takes the answer's request in the scan after it and hands it to the network, so the
    // peer gets one datagram of A1 A2 A3 from the block's port; `Done` is TRUE for one write, so
    // the trace holds `Done` written TRUE and, in the next cycle, FALSE, and the program counts
    // `finished` 1 and `failed` 0. A replay without a network gives the same outputs in every cycle,
    // and the peer hears nothing of it. Catches a recording that keeps no `Done` (the trace holds
    // no write of it, and the replay would count no `finished`); a replay that runs the sockets
    // (its first cycle counts no datagram taken, `taken` 0 where the recording's is 1); and a
    // replay that sends, which the peer would hear.
    let peer = Peer::new();
    let source = answering(peer.port);
    let (mut harness, port) = opened(&source, &peer);
    let mut sent = false;
    let trace = recording(&mut harness, |harness, _| {
        if !sent {
            sent = true;
            peer.send_to(port, &[0x31, 0x32]);
            return true;
        }
        // The scans wait for the network until the answer is done.
        counter(harness, "finished") < 1
    });
    assert_eq!(counter(&harness, "taken"), 1, "the datagram was taken");
    assert_eq!(counter(&harness, "finished"), 1, "the answer was done once");
    assert_eq!(counter(&harness, "failed"), 0, "no error was shown");

    let (answer, from) = peer.receive();
    assert_eq!(answer, [0xA1, 0xA2, 0xA3], "the first 3 bytes of `Tx`");
    assert_eq!(from, SocketAddr::from(([127, 0, 0, 1], port)));
    assert!(peer.hears_nothing(), "the recording's run answered once");

    let done: Vec<(usize, Vec<u8>)> = changes(&trace)
        .into_iter()
        .filter_map(|(cycle, change)| match change.kind {
            ChangeKind::VariableWrite { path, value, .. } if path == "P1.u.Done" => {
                Some((cycle, value))
            }
            _ => None,
        })
        .collect();
    let [(raised, up), (fell, down)] = done.as_slice() else {
        panic!("`Done` is written TRUE and FALSE again: {done:?}");
    };
    assert_eq!((up.as_slice(), down.as_slice()), (&[1u8][..], &[0u8][..]));
    assert_eq!(*fell, raised + 1, "FALSE in the next write");

    let report = replayed_with_a_peer(&source, &trace, &peer);
    assert_eq!(report.cycles, RECORDED);
    assert_eq!(report.first_difference, None, "{report:?}");
    assert_eq!(report.notes, Vec::<String>::new());
    assert!(peer.hears_nothing(), "the replay sent nothing");
}
