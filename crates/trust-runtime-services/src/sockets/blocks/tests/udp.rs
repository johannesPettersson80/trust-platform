//! A `UdpSocket` on a device (specification 49 §6 and §10 item 2): the device opens its socket where
//! `LocalHost` and `LocalPort` say, hands each datagram to its network to the `RemoteHost` and
//! `RemotePort` the block holds when it takes the request, writes the oldest datagram that arrived
//! into `RxBuffer`, and records what its network dropped. A device without a network reports
//! `NoNetwork`, and the load counts the block with the others. Each expected value is worked out
//! by hand from the section's words, for a socket whose `RxBuffer` holds 8 bytes and whose
//! `TxBuffer` holds 16, as the fake program has them.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::net::{Ipv4Addr, SocketAddrV4};

use smol_str::SmolStr;
use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::{BlockKind, Ends, Event};
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_core::value::Value;

use super::super::fakes::{Bench, Program, RX_AT, TX_AT};
use super::super::program::{block_count, BlockCount};
use super::super::{DeviceBlocks, NoNetwork};

/// Where the socket receives once the network opened it, for `LocalPort` 4001.
const LOCAL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 20), 4001);

/// A socket switched on, on every interface at `local_port`, and called a second time.
fn socket(local_port: u16) -> Program {
    let mut program = Program::new(BlockKind::UdpSocket);
    program.set("Enable", Value::Bool(true));
    program.set("LocalPort", Value::UInt(local_port));
    program.call();
    program
}

/// A socket on port 4001 that the network opened at the scan at 20 ms, with its bench.
fn open_socket() -> (Program, Bench) {
    let mut program = socket(4001);
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Opened(LOCAL), 5));
    program.call();
    bench.scan(&mut program, 20);
    (program, bench)
}

fn from(last: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, last), port)
}

#[test]
fn a_udp_socket_opens_on_its_local_address_and_is_ready_once_the_network_opened_it() {
    // Specification 49 §6 item 1 and §9: the block opens a socket on `LocalHost` and `LocalPort`,
    // once, and is `Connecting` until the network says that it opened, then `Ready` and
    // `Connected` with a link record of where it receives. Catches a block that connects or listens
    // in place of opening a socket, that shows `Ready` before the network opened the socket, that
    // opens an open socket again, or that records the opening as another place.
    let mut program = socket(4001);
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().opens, vec![(String::new(), 4001)]);
    assert_eq!(bench.wire.borrow().connects, Vec::<(String, u16)>::new());
    assert_eq!(bench.wire.borrow().listens, Vec::<(String, u16)>::new());
    assert_eq!(program.enumeration("State"), ("Connecting".to_string(), 1));
    assert!(!program.flag("Ready"));
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Opened(LOCAL), 5));
    program.call();
    bench.scan(&mut program, 20);
    assert!(program.flag("Ready"));
    assert_eq!(program.enumeration("State"), ("Connected".to_string(), 2));
    assert_eq!(bench.wire.borrow().opens.len(), 1);
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].link, "udp:Main.Block");
    assert_eq!(bench.records[0].kind, Kind::Connected);
    assert_eq!(bench.records[0].peer, "every interface, port 4001");
}

#[test]
fn a_socket_the_device_cannot_open_shows_why_in_its_outputs_and_its_link() {
    // Specification 49 §6 item 1 and §7: a device that cannot open the socket, here with no free
    // socket among its 4, gives its reason at once, and the block reports it as `NoFreeSocket`
    // (17) with the text of §7, in `State` `Failed` and as a `failed` record of its link. Catches a
    // block that leaves the failure of the open unsaid, so that it stays `Connecting` for good, or
    // that gives another cause.
    let mut program = socket(4001);
    program.set("Enable", Value::Bool(false));
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench.wire.borrow_mut().refuses_open = Some(Failure::no_free_socket(4));
    program.set("Enable", Value::Bool(true));
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(bench.wire.borrow().opens, vec![(String::new(), 4001)]);
    assert!(program.flag("Error"));
    assert_eq!(
        program.enumeration("ErrorID"),
        ("NoFreeSocket".to_string(), 17)
    );
    assert_eq!(
        program.text("LastError"),
        "no free socket: the device has 4 for blocks"
    );
    assert_eq!(program.enumeration("State"), ("Failed".to_string(), 4));
    assert!(!program.flag("Ready"));
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].kind, Kind::Failed);
    assert_eq!(bench.records[0].error.map(Cause::value), Some(17));
}

#[test]
fn a_changed_local_port_closes_the_socket_and_opens_it_on_the_new_port() {
    // Specification 49 §6 item 1: a change of `LocalPort` closes the socket and opens it on the new
    // address, and the old one's end is a record of the link. Catches a block that keeps the socket
    // on the old port, or that opens the new one without closing the old. The count of closes is
    // taken from the moment of the change: the first opening closed the connection that was still
    // idle, as every order that sets a connection does.
    let (mut program, mut bench) = open_socket();
    let before = bench.wire.borrow().closes;
    program.set("LocalPort", Value::UInt(4002));
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().closes - before, 1);
    assert_eq!(
        bench.wire.borrow().opens,
        vec![(String::new(), 4001), (String::new(), 4002)]
    );
    assert!(!program.flag("Ready"), "the new socket is not open yet");
    assert_eq!(program.enumeration("State"), ("Connecting".to_string(), 1));
    let kinds: Vec<Kind> = bench.records.iter().map(|record| record.kind).collect();
    assert_eq!(kinds, vec![Kind::Connected, Kind::Closed]);
}

#[test]
fn a_datagram_goes_to_remote_host_and_remote_port_as_they_stand_when_the_request_is_taken() {
    // Specification 49 §6 items 1 and 3: a send of the first 3 bytes of `TxBuffer` goes as one
    // datagram to the `RemoteHost` and `RemotePort` the block holds when it takes the request, and
    // a change of them only changes where the next send goes: the socket stays open. `Busy` is
    // TRUE until the network says the datagram is in its hands, and `Done` follows. Catches a send
    // over a TCP connection, a send to the address the socket opened on, and a changed
    // `RemoteHost` that closes the socket. The count of closes is taken from the moment before the
    // first send: the opening closed the connection that was still idle.
    let (mut program, mut bench) = open_socket();
    let before = bench.wire.borrow().closes;
    program.set("RemoteHost", Value::String(SmolStr::new("10.0.1.7")));
    program.set("RemotePort", Value::UInt(4002));
    program.area[TX_AT..TX_AT + 5].copy_from_slice(b"abcde");
    program.set("SendLength", Value::UDInt(3));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    let sent = bench.wire.borrow().sent_to.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (&sent[0].1[..], sent[0].2.as_str(), sent[0].3),
        (&b"abc"[..], "10.0.1.7", 4002)
    );
    assert_eq!(bench.wire.borrow().sent, Vec::<(u32, Vec<u8>)>::new());
    assert!(program.flag("Busy"));
    assert!(!program.flag("Done"));
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Sent(sent[0].0), 45));
    program.call();
    bench.scan(&mut program, 60);
    assert!(program.flag("Done"));
    assert!(!program.flag("Busy"));

    program.set("RemoteHost", Value::String(SmolStr::new("10.0.1.8")));
    program.set("RemotePort", Value::UInt(4003));
    program.area[TX_AT..TX_AT + 2].copy_from_slice(b"xy");
    program.set("SendLength", Value::UDInt(2));
    program.set("SendRequests", Value::UDInt(2));
    program.call();
    bench.scan(&mut program, 80);
    let sent = bench.wire.borrow().sent_to.clone();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        (&sent[1].1[..], sent[1].2.as_str(), sent[1].3),
        (&b"xy"[..], "10.0.1.8", 4003)
    );
    assert_eq!(bench.wire.borrow().opens.len(), 1);
    assert_eq!(bench.wire.borrow().closes - before, 0);
}

#[test]
fn a_send_with_no_bytes_is_a_datagram_without_bytes() {
    // Specification 49 §6 item 3: a `TxLength` of 0 sends a datagram without bytes, as UDP allows.
    // Catches a socket that settles the request at once, as a `TcpClient` does, so that the peer
    // never gets the datagram that tells it something by arriving.
    let (mut program, mut bench) = open_socket();
    program.set("RemoteHost", Value::String(SmolStr::new("10.0.1.7")));
    program.set("RemotePort", Value::UInt(4002));
    program.set("SendLength", Value::UDInt(0));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    let sent = bench.wire.borrow().sent_to.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, Vec::<u8>::new());
}

#[test]
fn a_datagram_is_written_whole_or_cut_to_rx_buffer_with_its_origin_one_per_write() {
    // Specification 49 §6 item 2: each write puts the oldest datagram into `RxBuffer` from its first
    // element, never two in one write. A datagram of 12 bytes is cut to the 8 elements of
    // `RxBuffer`, `Truncated` is set, and `FromHost` and `FromPort` name its origin. An empty one is
    // seen by its `FromPort`. Elements beyond `Received` keep what they held, and a write that
    // finds none sets `Received` to 0, `Truncated` to FALSE, `FromHost` empty and `FromPort` 0.
    // Catches a socket that splits a datagram over two scans, that writes two in one, that leaves
    // the last origin standing, or that cuts the front of a datagram instead of its end.
    let (mut program, mut bench) = open_socket();
    program.area[RX_AT..RX_AT + 8].copy_from_slice(b"ABCDEFGH");
    {
        let mut wire = bench.wire.borrow_mut();
        wire.datagrams
            .push_back((from(7, 4002), b"0123456789ab".to_vec()));
        wire.datagrams.push_back((from(9, 4003), Vec::new()));
        wire.datagrams.push_back((from(7, 4002), b"xyz".to_vec()));
    }
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(program.get("Received"), Value::UDInt(8));
    assert!(program.flag("Truncated"));
    assert_eq!(program.text("FromHost"), "10.0.1.7");
    assert_eq!(program.get("FromPort"), Value::UInt(4002));
    assert_eq!(&program.area[RX_AT..RX_AT + 8], b"01234567");
    assert_eq!(bench.wire.borrow().datagrams.len(), 2);

    program.call();
    bench.scan(&mut program, 60);
    assert_eq!(program.get("Received"), Value::UDInt(0));
    assert!(!program.flag("Truncated"));
    assert_eq!(program.text("FromHost"), "10.0.1.9");
    assert_eq!(program.get("FromPort"), Value::UInt(4003));
    assert_eq!(&program.area[RX_AT..RX_AT + 8], b"01234567");

    program.call();
    bench.scan(&mut program, 80);
    assert_eq!(program.get("Received"), Value::UDInt(3));
    assert!(!program.flag("Truncated"));
    assert_eq!(program.text("FromHost"), "10.0.1.7");
    assert_eq!(&program.area[RX_AT..RX_AT + 8], b"xyz34567");
    assert!(bench.wire.borrow().datagrams.is_empty());

    program.call();
    bench.scan(&mut program, 100);
    assert_eq!(program.get("Received"), Value::UDInt(0));
    assert!(!program.flag("Truncated"));
    assert_eq!(program.text("FromHost"), "");
    assert_eq!(program.get("FromPort"), Value::UInt(0));
}

#[test]
fn datagrams_wait_in_the_network_while_the_program_does_not_call_the_block() {
    // Specification 49 §4 item 2 and §6 item 2: the runtime writes a block only when the program
    // called it since the last write, so a datagram is not taken for a call that did not happen.
    // Catches a socket that takes a datagram without a write, which the program never sees.
    let (mut program, mut bench) = open_socket();
    bench
        .wire
        .borrow_mut()
        .datagrams
        .push_back((from(7, 4002), b"hello".to_vec()));
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().datagrams.len(), 1);
    assert_eq!(&program.area[RX_AT..RX_AT + 5], &[0; 5]);
    program.call();
    bench.scan(&mut program, 60);
    assert!(bench.wire.borrow().datagrams.is_empty());
    assert_eq!(&program.area[RX_AT..RX_AT + 5], b"hello");
}

#[test]
fn a_datagram_the_network_dropped_is_recorded_as_turned_away() {
    // Specification 49 §6 item 2 and §8 item 2: with `LocalPort` 0, a datagram from a host and port
    // that `connect` does not allow is dropped before the program sees it, and the link records it
    // as `turned_away` with where it came from. Catches a device that ignores what its network
    // dropped, so that the link shows a socket that never lost a datagram, and one that records it
    // as a connection or a failure.
    let mut program = socket(0);
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().opens, vec![(String::new(), 0)]);
    let chosen = SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 20), 49_152);
    {
        let mut wire = bench.wire.borrow_mut();
        wire.happened
            .push(Happened::Event(Event::Opened(chosen), 5));
        wire.happened.push(Happened::Dropped(
            Ends {
                local: Some(chosen),
                peer: from(9, 5000),
            },
            6,
        ));
    }
    program.call();
    bench.scan(&mut program, 20);
    let kinds: Vec<Kind> = bench.records.iter().map(|record| record.kind).collect();
    assert_eq!(kinds, vec![Kind::Connected, Kind::TurnedAway]);
    assert_eq!(bench.records[0].peer, "every interface, port 49152");
    assert_eq!(bench.records[1].peer, "10.0.1.9:5000");
    assert!(program.flag("Ready"), "a dropped datagram is no failure");
}

#[test]
fn a_device_without_a_network_fails_a_udp_socket_with_no_network() {
    // Specification 49 §10 item 2: on a device that serves no network every block fails with
    // `NoNetwork` (18), a `UdpSocket` too. Catches a device that tells such a socket that it runs
    // no UDP sockets, which is no reason the engineer can act on.
    let mut program = socket(4001);
    let mut blocks = DeviceBlocks::new(
        Box::new(NoNetwork::default()),
        Limits {
            bytes: 512,
            pieces: 8,
        },
        &SocketAllowList::default(),
    );
    let mut records = Vec::new();
    blocks.run(&mut program, 0, 1, &mut |record| records.push(record));
    program.call();
    blocks.run(&mut program, 20, 2, &mut |record| records.push(record));
    assert_eq!(
        program.enumeration("ErrorID"),
        ("NoNetwork".to_string(), 18)
    );
    assert_eq!(
        program.text("LastError"),
        "the device serves no network: name one in device.toml"
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].link, "udp:Main.Block");
}

#[test]
fn every_kind_of_block_counts_for_the_sockets_and_the_traffic_of_the_load() {
    // Specification 49 §10 item 2: the load takes a socket and the traffic's memory for each block,
    // a `UdpSocket` too, tells the `UdpSocket`s from the others because their sockets are of
    // another protocol, and takes one more socket for a program with a `TcpServer`. Catches a load
    // that reserves nothing for a block that the program then runs, or that gives a `UdpSocket` a
    // TCP socket's place.
    assert_eq!(
        block_count(&Program::new(BlockKind::TcpClient)),
        BlockCount {
            blocks: 1,
            udp: 0,
            serves: false
        }
    );
    assert_eq!(
        block_count(&Program::new(BlockKind::UdpSocket)),
        BlockCount {
            blocks: 1,
            udp: 1,
            serves: false
        }
    );
    assert_eq!(
        block_count(&Program::new(BlockKind::TcpServer)),
        BlockCount {
            blocks: 1,
            udp: 0,
            serves: true
        }
    );
}
