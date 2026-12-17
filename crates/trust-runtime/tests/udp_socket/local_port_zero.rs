//! A socket with `LocalPort` 0 (specification 49 §3 item 3, §6 items 1 and 2, §8 items 2 and 7): it
//! needs no entry of `listen`, receives on a port the network chooses, takes only datagrams from a
//! host and port that `connect` allows, and drops and counts the others.

use std::time::{Duration, Instant};

use smol_str::SmolStr;
use trust_runtime::value::Value;
use trust_runtime_core::sockets::history::Kind;

use super::{Peer, Plc, LINK};

/// The port the network chose for the socket: where its `connected` record says it receives.
pub(super) fn chosen_port(plc: &Plc) -> u16 {
    plc.records()
        .iter()
        .find(|record| record.kind == Kind::Connected)
        .and_then(|record| record.local)
        .expect("the connected record gives where the socket receives")
        .port()
}

/// Catches a socket with `LocalPort` 0 that needs an entry of `listen`, takes a datagram from a
/// host and port `connect` does not allow, or drops one silently: the list `listen` names nothing
/// and `connect` allows the first test socket only. A datagram of the second reaches no write; it
/// is counted as dropped and recorded as `turned_away` with its sender, and the link's `Detail`
/// words it; a datagram of the first is taken.
#[test]
fn a_socket_with_local_port_0_drops_and_counts_a_datagram_from_a_host_connect_does_not_allow() {
    let (allowed, stranger) = (Peer::new(), Peer::new());
    let mut plc = Plc::new(&[allowed.entry()], &[]);
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the socket opens", |plc| plc.bool("u.Ready"));
    let port = chosen_port(&plc);
    assert_ne!(port, 0, "the network chose a port");

    stranger.send_to(port, &[1, 1, 1]);
    allowed.send_to(port, &[2, 2]);
    plc.scan_until("the allowed datagram arrives", |plc| {
        plc.count("u.Received") > 0
    });
    assert_eq!(plc.bytes("Main.rx", 2), [2, 2]);
    assert_eq!(plc.port("u.FromPort"), allowed.port);

    // The stranger's datagram came first, and no write showed it.
    let until = Instant::now() + Duration::from_secs(10);
    while !plc.kinds().contains(&Kind::TurnedAway) {
        assert!(Instant::now() < until, "turned_away within 10 s");
        plc.scan();
        std::thread::sleep(Duration::from_millis(5));
    }
    let turned_away: Vec<_> = plc
        .records()
        .into_iter()
        .filter(|record| record.kind == Kind::TurnedAway)
        .collect();
    assert_eq!(turned_away.len(), 1);
    assert_eq!(turned_away[0].peer, format!("127.0.0.1:{}", stranger.port));
    plc.scan_until("the link counts it", |plc| {
        plc.traffic
            .link_view(LINK)
            .is_some_and(|view| view.counts.dropped == 1 && view.counts.bytes_in == 2)
    });
    plc.scan_until("Detail words it", |plc| {
        plc.detail()
            .ends_with(", 2 B in, 0 B out, 1 datagram dropped")
    });
}

/// Catches a reply that a socket with `LocalPort` 0 drops from the host its send resolved a name
/// entry's name to (§6 item 2, §3 item 3): `connect` names `localhost` and no address, so only the
/// name's addresses for the block's send are allowed. The socket sends to `localhost`, the test
/// socket answers from the port the name entry names, and the answer is taken.
#[test]
fn a_reply_from_an_address_that_a_name_entry_resolved_to_is_taken() {
    let peer = Peer::new();
    let mut plc = Plc::new(&[format!("localhost:{}", peer.port)], &[]);
    plc.set("remote_host", Value::String(SmolStr::new("localhost")));
    plc.set("remote_port", Value::UInt(peer.port));
    plc.set("enable", Value::Bool(true));
    plc.scan_until("the socket opens", |plc| plc.bool("u.Ready"));

    plc.set("tx_length", Value::UDInt(2));
    plc.set("send", Value::Bool(true));
    plc.scan_until("the send is done", |plc| plc.bool("u.Done"));
    let (datagram, from) = peer.receive();
    assert_eq!(datagram, [1, 2]);
    peer.send_to(from.port(), &[7, 8, 9]);
    plc.scan_until("the reply arrives", |plc| plc.count("u.Received") > 0);
    assert_eq!(plc.bytes("Main.rx", 3), [7, 8, 9]);
    assert_eq!(plc.port("u.FromPort"), peer.port);
    assert!(
        !plc.kinds().contains(&Kind::TurnedAway),
        "the reply was no stranger's"
    );
}
