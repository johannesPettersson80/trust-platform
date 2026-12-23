//! Specification 49 §6, §8 items 2 and 7 and §9 for a `Comm.UdpSocket`: each expected value is
//! worked out by hand from the items' rules, for the link `udp:Main.Sensor`. Times are
//! milliseconds of the runtime's clock. Each test names the wrong behaviour it catches.

use super::*;
use crate::sockets::client::LinkState;
use alloc::vec;
use core::net::Ipv4Addr;

const LINK: &str = "udp:Main.Sensor";

/// Where a socket with `LocalPort` 0 receives once open: every interface, the port the network
/// chose.
const CHOSEN: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 50_312);

/// A sender that `connect` does not allow.
const STRANGER: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 8), 5005);

/// The socket switched on at `at`, on `local_host`, empty for every interface, and `port`.
fn switched_on(local_host: &str, port: u16, at: u64) -> History {
    let mut history = History::new(LINK.to_string());
    let order = Order::Open {
        host: local_host.to_string(),
        port,
    };
    history.order(&order, at, utc(at), Carried::default());
    history
}

/// A record of `kind` for the link with `peer` and no other member.
fn record(kind: Kind, peer: &str) -> Record {
    Record {
        link: LINK.to_string(),
        kind,
        local: None,
        peer: peer.to_string(),
        address: None,
        error: None,
        text: None,
        attempts: None,
        down_ms: None,
        open_ms: None,
        carried: None,
        repeats: None,
    }
}

/// Catches a socket's opening recorded with the port it was given instead of the one the network
/// chose, without where it receives in words, or not counted as a connection; and its close
/// recorded without its time open and its bytes, or with a cause although the block closed it
/// (§8 items 2 and 7).
#[test]
fn a_sockets_opening_and_close_are_recorded_where_it_receives() {
    let mut history = switched_on("", 0, 0);
    history.note(&Event::Opened(CHOSEN), 10, utc(10));
    assert_eq!(
        history.take(10),
        vec![Record {
            local: Some(CHOSEN),
            ..record(Kind::Connected, "every interface, port 50312")
        }]
    );
    assert_eq!(history.counts().connections, 1);
    let carried = Carried {
        bytes_in: 120,
        bytes_out: 40,
    };
    history.order(&Order::Close, 5_010, utc(5_010), carried);
    assert_eq!(
        history.take(5_010),
        vec![Record {
            local: Some(CHOSEN),
            error: Some(Cause::None),
            open_ms: Some(5_000),
            carried: Some(carried),
            ..record(Kind::Closed, "every interface, port 50312")
        }]
    );
    assert_eq!(history.counts().failures, 0);
}

/// Catches a failed opening recorded without where the socket receives, an opening after it
/// without its attempts and how long the link was down, or either not counted (§8 items 2 and
/// 7).
#[test]
fn a_failed_opening_is_recorded_where_the_socket_receives() {
    let mut history = switched_on("192.168.10.5", 5005, 0);
    history.note(&Event::Failed(Failure::port_in_use(5005)), 0, utc(0));
    history.note(
        &Event::Failed(Failure::port_in_use(5005)),
        5_000,
        utc(5_000),
    );
    let local = SocketAddrV4::new(Ipv4Addr::new(192, 168, 10, 5), 5005);
    history.note(&Event::Opened(local), 10_000, utc(10_000));
    assert_eq!(
        history.take(10_000),
        vec![
            Record {
                error: Some(Cause::PortInUse),
                text: Some("port 5005 is in use".into()),
                attempts: Some(1),
                ..record(Kind::Failed, "192.168.10.5, port 5005")
            },
            Record {
                local: Some(local),
                attempts: Some(2),
                down_ms: Some(10_000),
                ..record(Kind::Connected, "192.168.10.5, port 5005")
            },
        ]
    );
    let counts = history.counts();
    assert_eq!((counts.connections, counts.failures), (1, 2));
}

/// Catches an error that closed an open socket recorded without its cause, or not counted as a
/// failure (§6 item 1, §8 items 2 and 7).
#[test]
fn an_error_that_closes_the_socket_is_recorded_with_its_cause() {
    let mut history = switched_on("", 5005, 0);
    let local = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 5005);
    history.note(&Event::Opened(local), 0, utc(0));
    history.take(0);
    let failure = Failure::other("receive on every interface, port 5005", "Out of memory");
    let carried = Carried {
        bytes_in: 8,
        bytes_out: 0,
    };
    history.note(&Event::Ended(failure, carried), 2_000, utc(2_000));
    assert_eq!(
        history.take(2_000),
        vec![Record {
            local: Some(local),
            error: Some(Cause::Other),
            text: Some("receive on every interface, port 5005: Out of memory".into()),
            open_ms: Some(2_000),
            carried: Some(carried),
            ..record(Kind::Closed, "every interface, port 5005")
        }]
    );
    assert_eq!(history.counts().failures, 1);
}

/// Catches a dropped datagram that is not counted, not recorded as `turned_away` with the
/// sender, or whose repeats within a minute are recorded instead of counted (§6 item 2, §8 items
/// 2 and 7).
#[test]
fn a_dropped_datagram_is_counted_and_turned_away() {
    let mut history = switched_on("", 0, 0);
    history.note(&Event::Opened(CHOSEN), 0, utc(0));
    history.take(0);
    let ends = Ends {
        local: Some(CHOSEN),
        peer: STRANGER,
    };
    history.dropped(ends, 100, utc(100));
    history.dropped(ends, 200, utc(200));
    assert_eq!(
        history.take(200),
        vec![Record {
            local: Some(CHOSEN),
            ..record(Kind::TurnedAway, "10.0.1.8:5005")
        }]
    );
    assert_eq!(history.counts().dropped, 2);
    assert_eq!(
        history.take(60_100),
        vec![Record {
            local: Some(CHOSEN),
            repeats: Some(1),
            ..record(Kind::TurnedAway, "10.0.1.8:5005")
        }]
    );
}

/// Catches a UDP socket's `Detail` that gives a TCP connection's peer, leaves out where it
/// receives or the datagrams it dropped, or words a single one as plural; and its opening or
/// failing `Detail` that says `listening on` as a server's does (§9).
#[test]
fn a_sockets_detail_says_where_it_receives() {
    let mut history = switched_on("", 0, 0);
    assert_eq!(
        history.detail(LinkState::Connecting, 0, Carried::default(), None, 0),
        "every interface, port 0"
    );
    history.note(&Event::Opened(CHOSEN), 0, utc(0));
    let carried = Carried {
        bytes_in: 120,
        bytes_out: 40,
    };
    assert_eq!(
        history.detail(LinkState::Connected, 5_000, carried, None, 0),
        "every interface, port 50312, open 5 s, 120 B in, 40 B out"
    );
    let ends = Ends {
        local: Some(CHOSEN),
        peer: STRANGER,
    };
    history.dropped(ends, 5_000, utc(5_000));
    assert_eq!(
        history.detail(LinkState::Connected, 5_000, carried, None, 0),
        "every interface, port 50312, open 5 s, 120 B in, 40 B out, 1 datagram dropped"
    );
    history.dropped(ends, 5_000, utc(5_000));
    history.dropped(ends, 5_000, utc(5_000));
    assert_eq!(
        history.detail(LinkState::Connected, 5_000, carried, None, 0),
        "every interface, port 50312, open 5 s, 120 B in, 40 B out, 3 datagrams dropped"
    );
    let mut failing = switched_on("192.168.10.5", 5005, 0);
    failing.note(&Event::Failed(Failure::port_in_use(5005)), 0, utc(0));
    assert_eq!(
        failing.detail(LinkState::Failed, 1_000, Carried::default(), Some(5_000), 0),
        "192.168.10.5, port 5005, attempt 1, next in 4 s"
    );
}
