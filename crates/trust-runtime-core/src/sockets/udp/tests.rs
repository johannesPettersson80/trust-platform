//! Specification 49 §3 item 3 and §6 items 1 and 2: where a UDP socket may open, what a write of
//! a datagram gives, and which datagrams a socket with `LocalPort` 0 takes. Each expected value is
//! worked out by hand from the items' rules and §3's example lists. Each test names the wrong
//! behaviour it catches.

use super::*;
use crate::sockets::cause::Cause;
use crate::sockets::ListenEntry;
use alloc::vec::Vec;

fn address(text: &str) -> SocketAddrV4 {
    text.parse().expect("an address and port")
}

fn lists(connect: &[&str], listen: &[&str]) -> SocketAllowList {
    let connect = connect
        .iter()
        .map(|entry| entry.parse().expect("a connect entry"))
        .collect();
    let listen: Vec<ListenEntry> = listen
        .iter()
        .map(|entry| match entry.parse::<i64>() {
            Ok(port) => ListenEntry::every_interface(port).expect("a port"),
            Err(_) => entry.parse().expect("a listen entry"),
        })
        .collect();
    SocketAllowList::new(connect, listen)
}

/// Catches a `LocalPort` other than 0 opened without its entry of `listen`, a `LocalPort` of 0
/// asked for one, or a `LocalHost` of `0.0.0.0` or a name taken with `LocalPort` 0 (§6 item 1).
#[test]
fn where_a_socket_may_open() {
    let allow = lists(&[], &["5005", "192.168.10.5:2222"]);
    assert_eq!(check_open(&allow, "", 5005), Ok(None));
    let refused = check_open(&allow, "", 5006).expect_err("no entry for 5006");
    assert_eq!(
        refused.text(),
        "not allowed: port 5006 is not in [runtime.sockets] listen"
    );
    assert_eq!(
        check_open(&allow, "192.168.10.5", 2222),
        Ok(Some(Ipv4Addr::new(192, 168, 10, 5)))
    );
    assert_eq!(check_open(&allow, "", 0), Ok(None));
    assert_eq!(
        check_open(&allow, "10.0.0.2", 0),
        Ok(Some(Ipv4Addr::new(10, 0, 0, 2)))
    );
    for local_host in ["0.0.0.0", "plc.local"] {
        let refused = check_open(&allow, local_host, 0).expect_err("no address of the computer");
        assert_eq!(refused.cause(), Cause::NotAllowed);
        assert_eq!(
            refused.text(),
            alloc::format!(
                "not allowed: LocalHost {local_host} is no address of this computer; leave \
                 LocalHost empty for every interface"
            )
        );
    }
}

/// Catches a datagram longer than `RxBuffer` not cut to it or not marked `Truncated`, one that
/// fits marked, or a write without the datagram's sender (§6 item 2).
#[test]
fn a_datagram_longer_than_the_buffer_is_cut_and_truncated() {
    let from = address("10.0.1.7:5005");
    let (delivery, fits) = Delivery::of(from, 10, 4);
    assert_eq!(fits, 4);
    assert_eq!(
        delivery,
        Delivery {
            received: 4,
            truncated: true,
            from: Some(from)
        }
    );
    let (delivery, fits) = Delivery::of(from, 4, 4);
    assert_eq!((fits, delivery.received, delivery.truncated), (4, 4, false));
    let (delivery, fits) = Delivery::of(from, 0, 4);
    assert_eq!((fits, delivery.received, delivery.truncated), (0, 0, false));
    assert_eq!(
        delivery.from,
        Some(from),
        "an empty datagram still has its sender"
    );
    assert_eq!(Delivery::default().from, None, "a write without a datagram");
}

/// Catches a socket with `LocalPort` 0 that takes a datagram from a host or a port `connect`
/// does not allow, refuses one from an address or a network entry, or takes one from where a
/// name resolved for a send once the name's entry is gone; and a socket on a port that `listen`
/// allows that refuses any datagram (§3 item 3, §6 item 2).
#[test]
fn a_socket_with_local_port_0_takes_what_connect_allows() {
    let allow = lists(
        &[
            "10.0.0.5:44818",
            "10.0.1.0/24:102",
            "sensor.plant.local:5005",
        ],
        &[],
    );
    let mut sources = Sources::default();
    assert!(sources.takes(&allow, 0, address("10.0.0.5:44818")));
    assert!(sources.takes(&allow, 0, address("10.0.1.7:102")));
    assert!(
        !sources.takes(&allow, 0, address("10.0.1.7:103")),
        "another port"
    );
    assert!(
        !sources.takes(&allow, 0, address("10.0.2.7:102")),
        "another host"
    );
    // The name resolved to 10.0.3.9 for a send: its reply from there is taken, at the entry's port.
    let reached = address("10.0.3.9:5005");
    assert!(!sources.takes(&allow, 0, reached), "before the send");
    sources.sent("Sensor.Plant.Local", reached);
    assert!(sources.takes(&allow, 0, reached));
    assert!(!sources.takes(&allow, 0, address("10.0.3.9:5006")));
    // A send to an address names no name.
    sources.sent("10.0.4.1", address("10.0.4.1:5005"));
    assert_eq!(sources.len(), 1);
    let without_name = lists(&["10.0.0.5:44818"], &[]);
    assert!(
        !sources.takes(&without_name, 0, reached),
        "the entry is gone"
    );
    // A socket on a port that `listen` allows takes every datagram.
    assert!(sources.takes(&without_name, 5005, address("10.0.2.7:9")));
    sources.clear();
    assert!(sources.is_empty());
}

/// Catches a socket that keeps every destination its sends reached by a name, without a bound.
#[test]
fn the_destinations_reached_by_name_are_bounded() {
    let mut sources = Sources::default();
    for port in 1..=100 {
        sources.sent(
            "sensor.plant.local",
            SocketAddrV4::new(Ipv4Addr::new(10, 0, 3, 9), port),
        );
    }
    assert_eq!(sources.len(), 64);
    // The same destination again is kept once.
    let last = SocketAddrV4::new(Ipv4Addr::new(10, 0, 3, 9), 100);
    sources.sent("sensor.plant.local", last);
    assert_eq!(sources.len(), 64);
}

/// Catches a send to a sender that the socket took a datagram from refused for want of an entry,
/// another port of that host, a name or a sender the socket never heard from let through without
/// one, an address that an entry allows treated as an answer, or senders kept after the close
/// (§6 item 3).
#[test]
fn a_send_answers_the_sender_of_a_datagram_it_took() {
    let allow = lists(&["127.0.0.1:4002"], &["4002"]);
    let mut sources = Sources::default();
    let sender = address("10.0.1.7:61234");
    assert_eq!(
        sources.answer(&allow, "10.0.1.7", 61234),
        None,
        "before its datagram"
    );
    sources.took(sender);
    assert!(sources.keeps(sender));
    assert_eq!(sources.answer(&allow, "10.0.1.7", 61234), Some(sender));
    assert_eq!(
        sources.answer(&allow, "10.0.1.7", 61235),
        None,
        "another port of that host"
    );
    assert_eq!(
        sources.answer(&allow, "10.0.1.8", 61234),
        None,
        "another host"
    );
    // A name is checked against `connect`, even one that resolves to the sender.
    assert_eq!(sources.answer(&allow, "sensor.plant.local", 61234), None);
    // An address that an entry allows is sent to as any destination is: it needs no answer.
    sources.took(address("127.0.0.1:4002"));
    assert_eq!(sources.answer(&allow, "127.0.0.1", 4002), None);
    // The same sender twice is kept once.
    sources.took(sender);
    assert_eq!(sources.len(), 2);
    sources.clear();
    assert!(sources.is_empty());
    assert_eq!(
        sources.answer(&allow, "10.0.1.7", 61234),
        None,
        "after the close"
    );
}

/// Catches a socket that keeps `0.0.0.0`, `255.255.255.255` or a multicast address as a sender,
/// or that answers a sender whose address `connect` refuses as the broadcast address of a network
/// entry (§3 item 1, §6 item 3).
#[test]
fn a_broadcast_or_no_destination_is_never_answered() {
    let allow = lists(&["10.0.1.0/24:102"], &[]);
    let mut sources = Sources::default();
    for from in ["0.0.0.0:5005", "255.255.255.255:5005", "224.0.0.251:5353"] {
        sources.took(address(from));
        assert!(!sources.keeps(address(from)), "{from} is kept");
    }
    assert!(sources.is_empty());
    // The last address of 10.0.1.0/24 is its broadcast address, which `connect` refuses.
    sources.took(address("10.0.1.255:102"));
    assert_eq!(sources.answer(&allow, "10.0.1.255", 102), None);
}

/// Catches a socket that keeps every sender without a bound, keeps one sender twice, or forgets
/// a sender that sent again before the older ones (§6 item 3).
#[test]
fn the_newest_64_senders_are_kept() {
    let mut sources = Sources::default();
    let sender = |port| SocketAddrV4::new(Ipv4Addr::new(10, 0, 1, 7), port);
    for port in 1..=100 {
        sources.took(sender(port));
    }
    // Ports 37 to 100 are the newest 64.
    assert_eq!(sources.len(), 64);
    assert!(!sources.keeps(sender(36)));
    assert!(sources.keeps(sender(37)));
    // Port 37 sends again and becomes the newest, so port 101 forgets port 38 in its place.
    sources.took(sender(37));
    sources.took(sender(101));
    assert_eq!(sources.len(), 64);
    assert!(sources.keeps(sender(37)));
    assert!(!sources.keeps(sender(38)));
    assert!(sources.keeps(sender(39)));
    assert!(sources.keeps(sender(101)));
}
