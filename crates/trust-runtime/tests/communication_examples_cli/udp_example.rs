//! The UDP socket example as its README runs it (specification 49 §3, §6, §8 items 2 to 4 and §9):
//! the tank's monitor asks its level transmitter for the level once a second, and the transmitter,
//! a second `UdpSocket` of the project, answers each request datagram to the port it came from.
//! The monitor shows the reading and where it came from, and says that the level is unknown after
//! 3 s without a reply, which the link does not (§6 item 3); `ctl traffic` lists each datagram with
//! its peer, and `ctl diagnose` gives the socket's steps. With `LocalPort` 0 for the monitor's
//! socket, the transmitter's answer is refused, as `connect` names no port that the network
//! chooses.

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::tcp_examples::{events_of, read, value};
use super::*;

/// The example's project under `examples`.
const EXAMPLE: &str = "communication/udp_socket";

/// Why a start was given up: another socket took a chosen port before the runtime opened it.
#[derive(Debug)]
struct Taken(u16);

/// A port that no UDP socket held a moment ago.
// port-retry-ok: `on_free_ports` starts the example again on fresh ports when one was taken
fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0")
        .and_then(|socket| socket.local_addr())
        .expect("a free loopback port")
        .port()
}

/// Runs `test` on two fresh ports, the tank's and the transmitter's, and again on others when
/// another socket took one before the runtime opened it, ten times at most.
fn on_free_ports(test: impl Fn(u16, u16) -> Result<(), Taken>) {
    let mut taken = Vec::new();
    for _ in 0..10 {
        match test(free_port(), free_port()) {
            Ok(()) => return,
            Err(Taken(port)) => taken.push(port),
        }
    }
    panic!("another socket took each chosen port before the runtime opened it: {taken:?}");
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// The example with the tank's port `tank` in place of 4001 and the transmitter's port
/// `transmitter` in place of 4002, in `runtime.toml` and in both programs; with `zero`, the tank's
/// socket has `LocalPort` 0.
fn start(tank: u16, transmitter: u16, zero: bool) -> runtime_process::Runtime {
    let tank_address = leak(format!("127.0.0.1:{tank}"));
    let transmitter_address = leak(format!("127.0.0.1:{transmitter}"));
    let tank_port = if zero {
        "LocalPort := 0".to_string()
    } else {
        format!("LocalPort := {tank}")
    };
    ExampleRuntime::new(EXAMPLE)
        .edit_source("runtime.toml", "127.0.0.1:4001", tank_address)
        .edit_source("runtime.toml", "127.0.0.1:4002", transmitter_address)
        .edit_source("src/tank_monitor.st", "LocalPort := 4001", leak(tank_port))
        .edit_source(
            "src/tank_monitor.st",
            "RemotePort := 4002",
            leak(format!("RemotePort := {transmitter}")),
        )
        .edit_source(
            "src/level_transmitter.st",
            "LocalPort := 4002",
            leak(format!("LocalPort := {transmitter}")),
        )
        .start()
}

/// Waits until both sockets are open, or one found its port taken.
fn sockets_open(runtime: &runtime_process::Runtime, ports: (u16, u16)) -> Result<(), Taken> {
    let mut taken = None;
    runtime.wait_until(WAIT, "both sockets to open", || {
        let sockets = read(
            runtime,
            &[
                "Tank.Asker.Ready",
                "Tank.Asker.ErrorID",
                "Transmitter.Socket.Ready",
                "Transmitter.Socket.ErrorID",
            ],
        );
        if sockets[1] == "PortInUse" {
            taken = Some(ports.0);
        } else if sockets[3] == "PortInUse" {
            taken = Some(ports.1);
        }
        taken.is_some() || (sockets[0] == true && sockets[2] == true)
    });
    taken.map_or(Ok(()), |port| Err(Taken(port)))
}

#[test]
fn the_udp_example_carries_the_libraries_it_uses_unchanged() {
    // An example stands on its own (its README, "What you need"), so it brings its libraries with
    // it: `Comm`, and `Alarm`, which `Comm.Link` uses. Each copy equals the shipped library, so the
    // example runs the blocks the library ships. Catches a copy left behind when the library
    // changes, and a manifest that takes a library from outside the example.
    let repo = runtime_process::repo_root();
    let example = repo.join("examples").join(EXAMPLE);
    let manifest = std::fs::read_to_string(example.join("trust-lsp.toml")).expect("the manifest");
    for library in ["comm", "alarm"] {
        assert!(
            manifest.contains(&format!("path = \"libraries/{library}\"")),
            "{library} from the example's own folder: {manifest}"
        );
        let file = format!("{library}.st");
        let shipped = std::fs::read(repo.join("libraries").join(library).join("src").join(&file))
            .expect("the shipped library");
        let copied = std::fs::read(
            example
                .join("libraries")
                .join(library)
                .join("src")
                .join(&file),
        )
        .unwrap_or_default();
        assert!(
            copied == shipped,
            "examples/{EXAMPLE}/libraries/{library}/src/{file} equals libraries/{library}/src/{file}"
        );
    }
}

#[test]
fn the_udp_example_reads_the_level_and_knows_when_the_transmitter_goes_silent() {
    // The README's steps, at its pace. Each expected value is the README's, which specification
    // 49 gives: the reading `0` with no level and `1250` for 1,250 mm (the example's protocol: the
    // level as decimal digits in one datagram); where it came from, the transmitter's address and
    // port (§6 item 2); the socket's `connected` event with where it receives, and its datagrams
    // with their peer in the traffic (§8 items 2 and 3); the level unknown 3 s after the
    // transmitter went, with the link still `Connected`, since UDP tells the sender nothing (§6
    // item 3); and the diagnosis of a socket that is open (§8 item 4). Catches a reading taken
    // from a part of a datagram, a reply shown without its sender, a datagram that the traffic
    // lists without its peer, a silence that the monitor does not notice, and a link that reports
    // a transmitter that is off.
    on_free_ports(|tank, transmitter| {
        let mut runtime = start(tank, transmitter, false);
        sockets_open(&runtime, (tank, transmitter))?;
        let peer = format!("127.0.0.1:{transmitter}");

        // Step 5: the monitor asks, the transmitter answers, and the level is 0.
        runtime.wait_until(WAIT, "the first reply", || {
            value(&runtime, "Tank.Replies").as_u64() >= Some(1)
        });
        assert_eq!(value(&runtime, "Tank.LevelMm"), 0);
        assert_eq!(value(&runtime, "Tank.LevelKnown"), true);
        assert_eq!(value(&runtime, "Tank.AnsweredBy"), peer.as_str());

        // Step 6: the level 1,250 mm: the datagram holds the digits 1250.
        runtime.ctl_ok(&["io-write", "%IW2", "1250"]);
        runtime.wait_until(WAIT, "the level of 1250 mm", || {
            value(&runtime, "Tank.LevelMm") == 1250
        });

        // Step 7: where each socket receives, as its `connected` event gives it.
        let events = events_of(&runtime, "udp:Tank.Asker");
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0]["event"], "connected", "{events:?}");
        assert_eq!(events[0]["peer"], format!("127.0.0.1, port {tank}"));
        assert_eq!(events[0]["local"], format!("127.0.0.1:{tank}"));

        // Step 8: the traffic, a datagram a line: the request out to the transmitter, the reading
        // in from it.
        let traffic = runtime.ctl_ok(&["traffic", "udp:Tank.Asker"]);
        let requests = format!(" out to {peer} 1 4c |L|");
        let readings = format!(" in from {peer} 4 31 32 35 30 |1250|");
        assert!(
            traffic.lines().any(|line| line.ends_with(&requests)),
            "the request in the traffic:\n{traffic}"
        );
        assert!(
            traffic.lines().any(|line| line.ends_with(&readings)),
            "the reading in the traffic:\n{traffic}"
        );

        // Step 9: the transmitter switched off. The level is unknown 3 s later, while the socket
        // and its link stay `Connected`, and the diagnosis finds the socket open.
        runtime.ctl_ok(&["io-write", "%IX0.0", "true"]);
        let off = Instant::now();
        runtime.wait_until(WAIT, "the level unknown", || {
            value(&runtime, "Tank.LevelKnown") == false
        });
        assert!(
            off.elapsed() >= Duration::from_secs(2),
            "after about 3 s without a reply: {:?}",
            off.elapsed()
        );
        let silent = read(
            &runtime,
            &[
                "Tank.Asker.State",
                "Tank.AskerLink.State",
                "Tank.Asker.Error",
            ],
        );
        assert_eq!(
            silent,
            [
                Value::from("Connected"),
                Value::from("Connected"),
                Value::from(false)
            ]
        );
        let diagnosis = runtime.ctl(&["diagnose", "udp:Tank.Asker"]);
        let printed = String::from_utf8_lossy(&diagnosis.stdout);
        let lines: Vec<&str> = printed.lines().collect();
        assert_eq!(diagnosis.status.code(), Some(0), "{printed}");
        assert_eq!(lines.len(), 5, "{printed}");
        assert_eq!(
            lines[0],
            format!("list        ok        0 ms  allowed by \"127.0.0.1:{tank}\"; allowed by \"{peer}\"")
        );
        assert_eq!(
            lines[2],
            "port        ok        0 ms  not tested: UDP has no connection to try"
        );
        assert_eq!(
            lines[4],
            format!("The socket is open on 127.0.0.1, port {tank}.")
        );

        // Step 10: the transmitter switched on again: the level is known again, and still 1250.
        runtime.ctl_ok(&["io-write", "%IX0.0", "false"]);
        runtime.wait_until(WAIT, "the level known again", || {
            value(&runtime, "Tank.LevelKnown") == true
        });
        assert_eq!(value(&runtime, "Tank.LevelMm"), 1250);

        // Step 11: the stop.
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}

#[test]
fn the_udp_example_with_local_port_0_gets_no_answer_because_connect_names_no_such_port() {
    // The README's Try-it-yourself (§3 item 1, §6 item 3, §7): the monitor's socket receives on a
    // port that the network chooses, so the transmitter's answer is a send to a port that no entry
    // of `connect` names, and it fails with `NotAllowed` and the address it refused. Catches an
    // answer that the list lets through, and a text that does not name the refused address.
    on_free_ports(|tank, transmitter| {
        let mut runtime = start(tank, transmitter, true);
        sockets_open(&runtime, (tank, transmitter))?;
        runtime.wait_until(WAIT, "the answer refused", || {
            value(&runtime, "Transmitter.Socket.ErrorID") == "NotAllowed"
        });
        let text = value(&runtime, "Transmitter.Socket.LastError");
        let text = text.as_str().expect("LastError").to_string();
        assert!(
            text.starts_with("not allowed: 127.0.0.1:")
                && text.ends_with(" is not in [runtime.sockets] connect"),
            "{text}"
        );
        assert_eq!(value(&runtime, "Tank.Replies"), 0, "no reply came");
        assert_eq!(value(&runtime, "Tank.LevelKnown"), false);
        runtime.ctl_ok(&["shutdown", "--exit"]);
        let status = runtime.wait_for_exit(WAIT);
        assert!(status.success(), "{status}\n{}", runtime.diagnostics());
        Ok(())
    });
}
