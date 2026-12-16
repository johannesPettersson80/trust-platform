//! The blocks of a program on a device, run against a fake network and a fake program (specification
//! 49 §4 to §6 and §8). The rules of the blocks are the portable core's, which its own tests prove;
//! these tests prove that the device reads the block's inputs, steps its connection, writes its
//! outputs, and keeps its events and traffic as the specification says.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use trust_runtime_core::sockets::cause::{Cause, Failure};
use trust_runtime_core::sockets::client::{BlockKind, Carried, Event};
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::link::Happened;
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_core::value::{Duration as PlcTime, Value};

use super::fakes::{ends, switched_on_client, Bench, Program, RX_AT, TX_AT};
use super::{DeviceBlocks, NoNetwork};

mod diagnosis;
mod traffic;
mod udp;

#[test]
fn a_block_the_program_has_not_called_orders_nothing() {
    // Catches a device that connects a block before its first call (§4 item 1).
    let mut program = switched_on_client();
    program.set("Calls", Value::UDInt(0));
    let bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().connects.len(), 0);
    assert_eq!(program.enumeration("State"), ("Disabled".to_string(), 5));
}

#[test]
fn an_enabled_client_connects_to_its_host_and_shows_the_connection() {
    // §4 item 1: `Enable` TRUE connects `Host` and `Port`, once, with the block's times; the
    // opened connection shows as `Connected` and in the link's record (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(
        bench.wire.borrow().connects,
        vec![("plc7.plant.local".to_string(), 102)]
    );
    assert_eq!(program.enumeration("State"), ("Connecting".to_string(), 1));
    assert!(!program.flag("Connected"));
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(bench.wire.borrow().connects.len(), 1);
    assert!(program.flag("Connected"));
    assert_eq!(program.enumeration("State"), ("Connected".to_string(), 2));
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].link, "tcp:Main.Block");
    assert_eq!(bench.records[0].kind, Kind::Connected);
    assert_eq!(bench.records[0].peer, "10.0.1.7:102");
}

#[test]
fn the_timing_of_a_blocks_attempts_follows_its_members() {
    // §4 item 1 and §8 item 6: the connection takes `Timeout`, `RetryTime` and `KeepAlive` from the
    // block, a `KeepAlive` of T#10s500ms in whole seconds rounded up, and a later change at once.
    let mut program = switched_on_client();
    program.set("Timeout", Value::Time(PlcTime::from_millis(2_000)));
    program.set("RetryTime", Value::Time(PlcTime::from_millis(3_000)));
    program.set("KeepAlive", Value::Time(PlcTime::from_millis(10_500)));
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    let first = bench.wire.borrow().timings[0].clone();
    assert_eq!(first.timeout.as_millis(), 2_000);
    assert_eq!(first.retry.as_millis(), 3_000);
    assert_eq!(first.keep_alive.map(|time| time.as_secs()), Some(11));
    program.set("KeepAlive", Value::Time(PlcTime::from_millis(0)));
    program.call();
    bench.scan(&mut program, 20);
    let timings = bench.wire.borrow().timings.clone();
    assert_eq!(timings.len(), 2);
    assert_eq!(timings[1].keep_alive, None);
}

#[test]
fn a_failed_attempt_shows_its_cause_in_the_blocks_outputs() {
    // §7: a failed attempt sets `Error`, `ErrorID` (`NoFreeSocket` is 17) and `LastError` with the
    // text the chip's failure gives, and the link records the failure (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench.wire.borrow_mut().happened.push(Happened::Event(
        Event::Failed(Failure::no_free_socket(4)),
        5,
    ));
    program.call();
    bench.scan(&mut program, 20);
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
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].kind, Kind::Failed);
    assert_eq!(bench.records[0].error.map(Cause::value), Some(17));
}

#[test]
fn a_send_gives_the_connection_the_first_tx_length_bytes_of_tx_buffer() {
    // §4 item 4: a request with `TxLength` 3 sends the first 3 elements of `TxBuffer`, and the
    // send is `Done` once the connection says its bytes are in the network's hands.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    program.area[TX_AT..TX_AT + 5].copy_from_slice(b"abcde");
    program.set("SendLength", Value::UDInt(3));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    let sent = bench.wire.borrow().sent.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, b"abc".to_vec());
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
}

#[test]
fn a_send_longer_than_tx_buffer_fails_with_its_length_and_sends_nothing() {
    // §4 item 4: a `TxLength` of 20 for a `TxBuffer` of 16 elements fails with `TxLengthTooLarge`
    // and hands no byte to the connection.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    program.set("SendLength", Value::UDInt(20));
    program.set("SendRequests", Value::UDInt(1));
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().sent.len(), 0);
    assert!(program.flag("Error"));
    assert!(program.text("LastError").contains("20"));
}

#[test]
fn arriving_bytes_fill_rx_buffer_from_its_first_element_and_are_counted() {
    // §4 item 3: the 5 bytes that arrived are written into `RxBuffer` of 8 elements, and `Received`
    // counts them for that call.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().incoming = b"hello".to_vec();
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(&program.area[RX_AT..RX_AT + 5], b"hello");
    assert_eq!(program.get("Received"), Value::UDInt(5));
    assert_eq!(bench.wire.borrow().incoming.len(), 0);
}

#[test]
fn bytes_wait_in_the_connection_while_the_program_does_not_call_the_block() {
    // §4 item 2: the runtime writes a block only when the program called it since the last write,
    // so no byte is delivered to a buffer for a call that did not happen.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().incoming = b"hello".to_vec();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().incoming.len(), 5);
    assert_eq!(&program.area[RX_AT..RX_AT + 5], &[0; 5]);
}

#[test]
fn switching_a_block_off_closes_its_connection_and_records_the_close() {
    // §4 item 1: `Enable` FALSE closes the connection at once; the link records the close with no
    // cause and the bytes the connection carried each way (§8 item 2).
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().carried = Carried {
        bytes_in: 5,
        bytes_out: 3,
    };
    // The first scan's order to connect closed the idle connection once; count the switch-off's.
    let before = bench.wire.borrow().closes;
    program.set("Enable", Value::Bool(false));
    program.call();
    bench.scan(&mut program, 40);
    assert_eq!(bench.wire.borrow().closes - before, 1);
    assert_eq!(program.enumeration("State"), ("Disabled".to_string(), 5));
    assert!(!program.flag("Connected"));
    let closed = bench.records.last().unwrap();
    assert_eq!(closed.kind, Kind::Closed);
    // `closed` with no cause is recorded as the cause `None`, as the host's link records it.
    assert_eq!(closed.error, Some(Cause::None));
    assert_eq!(
        closed.carried,
        Some(Carried {
            bytes_in: 5,
            bytes_out: 3
        })
    );
}

#[test]
fn a_server_listens_on_its_local_host_and_shows_the_client_that_connected() {
    // §5 items 1 and 2: the server's host is its `LocalHost`, empty for every interface; a client
    // that connects shows as `ClientHost` and `ClientPort`.
    let mut program = Program::new(BlockKind::TcpServer);
    program.set("Enable", Value::Bool(true));
    program.set("Port", Value::UInt(502));
    program.call();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    assert_eq!(bench.wire.borrow().listens, vec![(String::new(), 502)]);
    assert_eq!(bench.wire.borrow().connects.len(), 0);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    assert!(program.flag("Connected"));
    assert_eq!(program.text("ClientHost"), "10.0.1.7");
    assert_eq!(program.get("ClientPort"), Value::UInt(102));
    assert_eq!(bench.records[0].link, "tcp_server:Main.Block");
}

#[test]
fn a_device_without_a_network_fails_each_block_with_no_network() {
    // Specification 49 §10 item 2: on a device that serves no network, an enabled block fails with
    // `NoNetwork` (18), whose text names `device.toml`.
    let mut program = switched_on_client();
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
    assert!(program.flag("Error"));
    assert_eq!(
        program.enumeration("ErrorID"),
        ("NoNetwork".to_string(), 18)
    );
    assert_eq!(
        program.text("LastError"),
        "the device serves no network: name one in device.toml"
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, Kind::Failed);
}

#[test]
fn ending_the_program_closes_every_connection_and_records_the_last_events() {
    // A stop, a fault or a restart closes the blocks' connections, and each link records `closed`
    // with the bytes it carried (§8 item 2); the traffic stays readable, and the next scan finds
    // the blocks anew.
    let mut program = switched_on_client();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    bench
        .wire
        .borrow_mut()
        .happened
        .push(Happened::Event(Event::Connected(ends()), 5));
    program.call();
    bench.scan(&mut program, 20);
    bench.wire.borrow_mut().carried = Carried {
        bytes_in: 7,
        bytes_out: 9,
    };
    // The first scan's order to connect closed the idle connection once; count the end's.
    let before = bench.wire.borrow().closes;
    bench.blocks.finish();
    assert_eq!(bench.wire.borrow().closes - before, 1);
    let last = bench.blocks.take_last_records();
    let closed = last.last().unwrap();
    assert_eq!(closed.kind, Kind::Closed);
    assert_eq!(
        closed.carried,
        Some(Carried {
            bytes_in: 7,
            bytes_out: 9
        })
    );
    assert_eq!(bench.blocks.take_last_records().len(), 0);
    assert!(bench.blocks.traffic_part("tcp:Main.Block", None).is_some());
    // Ending twice closes nothing more.
    bench.blocks.finish();
    assert_eq!(bench.wire.borrow().closes - before, 1);
}
