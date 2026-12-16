//! A `UdpSocket` on a device (specification 49 §6 and §10 item 2): a device runs none yet, so its
//! block says so, or says `NoNetwork` where the device has no network, and the load counts it with
//! the other blocks.

use alloc::boxed::Box;
use alloc::string::ToString;
use alloc::vec::Vec;

use smol_str::SmolStr;
use trust_runtime_core::sockets::client::BlockKind;
use trust_runtime_core::sockets::history::Kind;
use trust_runtime_core::sockets::traffic::Limits;
use trust_runtime_core::sockets::SocketAllowList;
use trust_runtime_core::value::Value;

use super::super::program::{block_count, BlockCount};
use super::super::{DeviceBlocks, NoNetwork};
use super::{Bench, Program};

#[test]
fn a_udp_sockets_datagram_outputs_show_a_write_that_found_no_datagram() {
    // Specification 49 §6 item 2: a write that finds no datagram sets `Truncated` to FALSE,
    // `FromHost` empty and `FromPort` 0, and `Ready` says that the socket is open, which a socket
    // that never opened is not. Catches a device that leaves these outputs at what the program
    // held before, so that a block shows the origin of a datagram it never received.
    let mut program = Program::new(BlockKind::UdpSocket);
    program.set("Enable", Value::Bool(true));
    program.set("LocalPort", Value::UInt(4001));
    program.set("Ready", Value::Bool(true));
    program.set("Truncated", Value::Bool(true));
    program.set("FromHost", Value::String(SmolStr::new("10.0.1.7")));
    program.set("FromPort", Value::UInt(4002));
    program.call();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    program.call();
    bench.scan(&mut program, 20);
    assert!(!program.flag("Ready"));
    assert!(!program.flag("Truncated"));
    assert_eq!(program.text("FromHost"), "");
    assert_eq!(program.get("FromPort"), Value::UInt(0));
}

#[test]
fn a_udp_socket_fails_where_the_device_runs_none_yet() {
    // Specification 49 §6 item 1 and §10 item 2: a device whose network runs no UDP socket yet
    // reports the open as the block's failure, in its outputs and its link, `Other` (19) with the
    // text of a socket that could not open, and it opens where `LocalHost` and `LocalPort` say.
    // Catches a device that finds no `UdpSocket` and leaves it silent, that runs it as a TCP client
    // of `Host` and `Port`, or that reports no failure.
    let mut program = Program::new(BlockKind::UdpSocket);
    program.set("Enable", Value::Bool(true));
    program.set("LocalPort", Value::UInt(4001));
    program.call();
    let mut bench = Bench::new(&mut program, Limits::COMPUTER);
    program.call();
    bench.scan(&mut program, 20);
    assert_eq!(bench.wire.borrow().connects.len(), 0);
    assert_eq!(bench.wire.borrow().listens.len(), 0);
    assert!(program.flag("Error"));
    assert_eq!(program.enumeration("ErrorID"), ("Other".to_string(), 19));
    assert_eq!(
        program.text("LastError"),
        "open a socket on every interface, port 4001: this device does not run UDP sockets yet"
    );
    assert_eq!(program.enumeration("State"), ("Failed".to_string(), 4));
    assert_eq!(bench.records.len(), 1);
    assert_eq!(bench.records[0].link, "udp:Main.Block");
    assert_eq!(bench.records[0].kind, Kind::Failed);
}

#[test]
fn a_device_without_a_network_fails_a_udp_socket_with_no_network() {
    // Specification 49 §10 item 2: on a device that serves no network every block fails with
    // `NoNetwork` (18), a `UdpSocket` too. Catches a device that tells such a socket that it runs
    // no UDP sockets, which is no reason the engineer can act on.
    let mut program = Program::new(BlockKind::UdpSocket);
    program.set("Enable", Value::Bool(true));
    program.set("LocalPort", Value::UInt(4001));
    program.call();
    let mut blocks = DeviceBlocks::new(
        Box::new(NoNetwork),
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
    // a `UdpSocket` too, and one more socket for a program with a `TcpServer`. Catches a load that
    // reserves nothing for a block that the program then runs.
    assert_eq!(
        block_count(&Program::new(BlockKind::TcpClient)),
        BlockCount {
            blocks: 1,
            serves: false
        }
    );
    assert_eq!(
        block_count(&Program::new(BlockKind::UdpSocket)),
        BlockCount {
            blocks: 1,
            serves: false
        }
    );
    assert_eq!(
        block_count(&Program::new(BlockKind::TcpServer)),
        BlockCount {
            blocks: 1,
            serves: true
        }
    );
}
