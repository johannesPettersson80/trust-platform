//! A block's `KeepAlive` on its connection, as Linux reports the connection's timer in
//! `/proc/net/tcp` (specification 49 §8 item 6).

use std::net::Ipv4Addr;
use std::sync::mpsc;
use std::time::Duration;

use trust_runtime::value::{Duration as PlcTime, Value};

use super::{entry, hold, Plc, Server};

/// A program whose client takes its `KeepAlive` from the test.
const KEEPING: &str = r#"
PROGRAM Main
VAR
    c : Comm.TcpClient;
    enable : BOOL;
    port : UINT;
    keep_alive : TIME := T#30s;
    rx : ARRAY[0..15] OF BYTE;
    tx : ARRAY[0..15] OF BYTE;
END_VAR
    c(Enable := enable, Host := '127.0.0.1', Port := port, KeepAlive := keep_alive,
      RxBuffer := rx, TxBuffer := tx);
END_PROGRAM
"#;

/// Linux's timer on the connection from this computer's port `client` to its port `server`, as
/// `/proc/net/tcp` gives it: its kind, 2 for the keep-alive and 0 for none, and the clock ticks,
/// hundredths of a second, until it runs out.
fn timer(client: u16, server: u16) -> (u32, u64) {
    let table = std::fs::read_to_string("/proc/net/tcp").expect("/proc/net/tcp");
    // The table gives an address as the number its bytes make in this computer's byte order.
    let loopback = u32::from_ne_bytes(Ipv4Addr::LOCALHOST.octets());
    let (from, to) = (
        format!("{loopback:08X}:{client:04X}"),
        format!("{loopback:08X}:{server:04X}"),
    );
    table
        .lines()
        .skip(1)
        .find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            if fields.get(1) != Some(&from.as_str()) || fields.get(2) != Some(&to.as_str()) {
                return None;
            }
            let (kind, ticks) = fields.get(5)?.split_once(':')?;
            Some((
                u32::from_str_radix(kind, 16).ok()?,
                u64::from_str_radix(ticks, 16).ok()?,
            ))
        })
        .expect("the connection in /proc/net/tcp")
}

/// Specification 49 §8 item 6, worked by hand: the connection of a block whose `KeepAlive` is
/// T#7s carries Linux's keep-alive timer (kind 2), its first probe at most 7 s (700 ticks) away;
/// with T#0s it carries none (kind 0). Catches a `KeepAlive` that does not reach the connection:
/// the system's own keep-alive would leave no timer, or one two hours away, and the block's default
/// one 3,000 ticks away.
#[test]
fn a_blocks_keep_alive_reaches_its_connection() {
    for (keep_alive, kind) in [(7_000, 2), (0, 0)] {
        let (client_port, client_ports) = mpsc::channel();
        let server = Server::start(move |stream| {
            let port = stream.peer_addr().expect("the client's address").port();
            client_port.send(port).expect("the test waits for the port");
            hold(stream);
        });
        let mut plc = Plc::with_program(KEEPING, &[entry(server.port)]);
        plc.set("keep_alive", Value::Time(PlcTime::from_millis(keep_alive)));
        plc.connect(server.port);
        let client = client_ports
            .recv_timeout(Duration::from_secs(10))
            .expect("the client's port");
        let (found, ticks) = timer(client, server.port);
        assert_eq!(found, kind, "KeepAlive {keep_alive} ms: the timer's kind");
        if kind == 2 {
            assert!(
                (1..=700).contains(&ticks),
                "KeepAlive T#7s: the first probe {ticks} ticks away"
            );
        }
    }
}
