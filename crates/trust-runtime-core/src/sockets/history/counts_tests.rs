//! Specification 49 §8 item 7: each expected value is worked out by hand from the item's rules, for
//! a client whose `Host` is `10.0.0.5` and `Port` 2000, and a server listening on every interface,
//! port 2000. Times of events are milliseconds of the runtime's clock; times of pieces are
//! microseconds since 1970 (UTC). Each test names the wrong behaviour it catches.

use alloc::string::{String, ToString};
use core::net::{Ipv4Addr, SocketAddrV4};

use crate::sockets::cause::Failure;
use crate::sockets::client::{Carried, Ends, Event, Order};
use crate::sockets::history::{utc, Counts, History};
use crate::sockets::traffic::Direction;

const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 2000),
};

/// A client of the server: 10.0.0.9:50100 reaching its port 2000.
const CLIENT: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 2000)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 9), 50_100),
};

/// 2026-12-13T10:15:42Z in microseconds since 1970.
const AT: u64 = 1_797_156_942_000_000;

fn connect(host: &str) -> Order {
    Order::Connect {
        host: host.to_string(),
        port: 2000,
    }
}

fn client() -> History {
    let mut history = History::new("tcp:Main.Client".to_string());
    history.order(&connect("10.0.0.5"), 0, utc(0), Carried::default());
    history
}

fn server() -> History {
    let mut history = History::new("tcp_server:Main.Server".to_string());
    let listen = Order::Listen {
        host: String::new(),
        port: 2000,
    };
    history.order(&listen, 0, utc(0), Carried::default());
    history
}

fn refused() -> Event {
    Event::Failed(Failure::refused("10.0.0.5", 2000))
}

fn counted(connections: u64, failures: u64) -> Counts {
    Counts {
        connections,
        failures,
        ..Counts::default()
    }
}

/// Catches failures counted from the records, which item 2 throttles, in place of the events: the
/// client is refused at 1, 6 and 11 s, of which item 2 records the first alone, connects at 16 s,
/// its peer ends the connection at 20 s, it is refused once more at 25 s and connects at 30 s. So
/// 2 connections, and 3 + 1 + 1 = 5 failures: three attempts, the peer's end, one attempt.
#[test]
fn a_client_counts_each_failed_attempt_and_its_peers_end() {
    let mut history = client();
    for at in [1_000, 6_000, 11_000] {
        history.note(&refused(), at, utc(at));
    }
    history.note(&Event::Connected(ENDS), 16_000, utc(16_000));
    let carried = Carried {
        bytes_in: 12,
        bytes_out: 8,
    };
    let peer_closed = Failure::closed_by_peer("10.0.0.5", 2000);
    history.note(&Event::Ended(peer_closed, carried), 20_000, utc(20_000));
    history.note(&refused(), 25_000, utc(25_000));
    history.note(&Event::Connected(ENDS), 30_000, utc(30_000));
    assert_eq!(history.counts(), counted(2, 5));
}

/// Catches a refused address left uncounted, and the block's own closes or a refused send counted
/// as failures: the list refuses the address at 1 s (1 failure); the program moves the block to
/// 10.0.0.6 at 2 s, which closes nothing; it connects at 3 s (1 connection); a send is refused for
/// a busy block at 3.5 s, which is no attempt; and `Enable` goes FALSE at 4 s, which closes the
/// connection with no cause.
#[test]
fn a_refused_address_is_a_failure_and_the_blocks_own_close_is_none() {
    let mut history = client();
    history.note(
        &Event::Failed(Failure::not_in_connect("10.0.0.5", 2000)),
        1_000,
        utc(1_000),
    );
    history.order(&connect("10.0.0.6"), 2_000, utc(2_000), Carried::default());
    history.note(&Event::Connected(ENDS), 3_000, utc(3_000));
    history.note(
        &Event::SendFailed(1, Failure::send_busy()),
        3_500,
        utc(3_500),
    );
    history.order(&Order::Close, 4_000, utc(4_000), Carried::default());
    assert_eq!(history.counts(), counted(1, 1));
}

/// Catches a server whose client leaves counted as failing, a failure of its port shown while it
/// serves a client, or a client turned away counted as its connection: its port fails to listen at
/// 1 s (1 failure), listens at 2 s, a client connects at 3 s (1 connection), the port fails at
/// 3.5 s while the block serves that client, which it does not show (§5 item 1), the port turns
/// away another client at 3.6 s, the client leaves at 4 s and another connects at 5 s (2
/// connections).
#[test]
fn a_server_counts_its_clients_and_its_failed_attempts_to_listen() {
    let mut history = server();
    history.note(
        &Event::Failed(Failure::port_in_use(2000)),
        1_000,
        utc(1_000),
    );
    history.note(&Event::Listening, 2_000, utc(2_000));
    history.note(&Event::Connected(CLIENT), 3_000, utc(3_000));
    history.note(
        &Event::Failed(Failure::port_in_use(2000)),
        3_500,
        utc(3_500),
    );
    let other = Ends {
        peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 10), 50_200),
        ..CLIENT
    };
    history.turned_away(other, 3_600, utc(3_600));
    let left = Failure::closed_by_peer("10.0.0.9", 50_100);
    history.note(&Event::Ended(left, Carried::default()), 4_000, utc(4_000));
    history.note(&Event::Connected(CLIENT), 5_000, utc(5_000));
    assert_eq!(history.counts(), counted(2, 1));
}

/// Catches the directions mixed up, a later piece not adding up, the time of the first piece kept
/// in place of the latest, and an empty piece counted: 10 bytes in at `AT`, 4 out 1 ms later, 6
/// in 2 ms later and nothing out 3 ms later give 16 bytes in, last at `AT` + 2,000 µs, and 4 out,
/// last at `AT` + 1,000 µs.
#[test]
fn the_bytes_add_up_each_way_with_the_time_of_the_latest_piece() {
    let mut history = client();
    history.piece(Direction::In, 10, AT);
    history.piece(Direction::Out, 4, AT + 1_000);
    history.piece(Direction::In, 6, AT + 2_000);
    history.piece(Direction::Out, 0, AT + 3_000);
    assert_eq!(
        history.counts(),
        Counts {
            bytes_in: 16,
            bytes_out: 4,
            last_in_us: Some(AT + 2_000),
            last_out_us: Some(AT + 1_000),
            ..Counts::default()
        }
    );
}
