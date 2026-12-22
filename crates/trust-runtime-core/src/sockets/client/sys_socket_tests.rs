//! Specification 49 §14 item 2: what the rules of a block of the SysSocket layer add to those of the
//! Comm library's blocks. Each expected value is worked out by hand from the item, for a block
//! connected to `10.0.0.5` and port 2000. Each test names the wrong behaviour it catches.

use super::*;
use alloc::string::ToString;
use core::net::Ipv4Addr;

/// The ends of a connection to the block's server.
const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 2000),
};

/// The size of the layer's send buffer.
const BUFFER: usize = 4_096;

/// The block's inputs after `calls` calls, switched on or off, having noted `requests` send
/// requests, the last for `tx_length` bytes.
fn inputs(calls: u32, enable: bool, requests: u32, tx_length: u32) -> Inputs {
    Inputs {
        calls,
        enable,
        host: "10.0.0.5".to_string(),
        port: 2000,
        requests,
        tx_length,
    }
}

/// `rules` for a block called once, switched on and connected.
fn connected(rules: Client) -> Client {
    let mut client = rules;
    let first = inputs(1, true, 0, 0);
    assert!(client.started(&first));
    client.order(&first);
    client.note(Event::Connected(ENDS));
    client
}

/// What the requests noted so far, the last for `tx_length` bytes, start.
fn take(client: &mut Client, requests: u32, tx_length: u32) -> Option<Request> {
    client.take_request(&inputs(2, true, requests, tx_length), || Ok(BUFFER))
}

/// Three calls of one scan gather 10, 20 and 30 bytes, so the request is one, of 30. The next scan's
/// is taken while the first is on its way. Catches a scan's bytes sent once for each call, and a
/// send refused because the network has not taken the last one yet.
#[test]
fn a_scan_asks_for_one_request_and_requests_follow_one_another() {
    let mut client = connected(Client::default().of_sys_socket(true));
    assert_eq!(
        take(&mut client, 3, 30),
        Some(Request::Send { id: 0, len: 30 })
    );
    assert_eq!(take(&mut client, 3, 30), None, "the scan asked for one");
    assert_eq!(
        take(&mut client, 4, 5),
        Some(Request::Send { id: 1, len: 5 })
    );
    let shown = client.write(&inputs(2, true, 4, 5), 0);
    assert_eq!((shown.busy, shown.error), (false, false));
    assert_eq!(client.sending(), 2);
    client.note(Event::Sent(0));
    assert_eq!(client.sending(), 1);
    client.note(Event::Sent(1));
    assert_eq!(client.sending(), 0);
    client.note(Event::Sent(1));
    assert_eq!(client.sending(), 0, "a stale report");
}

/// `Busy` is TRUE from the 64th request on its way until one of them went; the 65th is refused.
/// Catches a queue without an end, which a peer that reads nothing would fill the memory with.
#[test]
fn busy_shows_the_64th_request_on_its_way() {
    let mut client = connected(Client::default().of_sys_socket(true));
    for request in 1..=63 {
        assert!(matches!(
            take(&mut client, request, 1),
            Some(Request::Send { .. })
        ));
    }
    assert!(!client.write(&inputs(3, true, 63, 1), 0).busy, "63");
    assert_eq!(
        take(&mut client, 64, 1),
        Some(Request::Send { id: 63, len: 1 })
    );
    assert!(client.write(&inputs(4, true, 64, 1), 0).busy, "64");
    assert_eq!(take(&mut client, 65, 1), Some(Request::Settled));
    let shown = client.write(&inputs(5, true, 65, 1), 0);
    assert_eq!((shown.busy, shown.error_id), (true, Cause::SendBusy));
    client.note(Event::Sent(0));
    assert!(!client.write(&inputs(6, true, 65, 1), 0).busy, "63 again");
}

/// The first of three datagrams is refused and the others go: the refusal shows at the next write
/// and at no later one, with the socket open and the third on its way. A failure of the connection
/// shows until it opens again. Catches a refusal that a later send hides, or that each later write
/// reports as a new one.
#[test]
fn a_failed_send_shows_at_one_write() {
    let mut client = connected(Client::udp().of_sys_socket(true));
    for request in 1..=3 {
        assert!(take(&mut client, request, 4).is_some());
    }
    client.note(Event::SendFailed(
        0,
        Failure::not_in_connect("10.0.0.9", 2000),
    ));
    client.note(Event::Sent(1));
    let shown = client.write(&inputs(3, true, 3, 4), 0);
    assert_eq!(
        (shown.connected, shown.error, shown.error_id),
        (true, true, Cause::NotAllowed)
    );
    assert_eq!(client.sending(), 1);
    let shown = client.write(&inputs(4, true, 3, 4), 0);
    assert_eq!(
        (shown.connected, shown.error, shown.error_id),
        (true, false, Cause::None)
    );
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    for calls in [5, 6] {
        let shown = client.write(&inputs(calls, true, 3, 4), 0);
        assert_eq!(
            (shown.connected, shown.error_id),
            (false, Cause::ClosedByPeer)
        );
    }
}

/// A scan sends and switches the block off: the close waits until the request, which the runtime
/// takes after that scan, has gone. Catches the last message of a program lost because it closed the
/// socket in the same scan.
#[test]
fn a_close_waits_for_the_sends() {
    let mut client = connected(Client::default().of_sys_socket(true));
    let off = inputs(2, false, 1, 14);
    assert!(client.close_waits(&off, 1_000), "the request is not taken");
    assert_eq!(
        client.take_request(&off, || Ok(BUFFER)),
        Some(Request::Send { id: 0, len: 14 })
    );
    let shown = client.write(&off, 0);
    assert_eq!(
        (shown.connected, shown.state),
        (true, LinkState::Connected),
        "until the bytes went"
    );
    assert!(client.close_waits(&off, 1_020), "on its way");
    client.note(Event::Sent(0));
    assert!(!client.close_waits(&off, 1_040));
    assert_eq!(client.order(&off), Order::Close);
    let shown = client.write(&off, 0);
    assert_eq!(
        (shown.connected, shown.state, shown.error),
        (false, LinkState::Disabled, false)
    );
}

/// A peer that takes nothing holds a close back for 5 s, counted from the close, and the send then
/// ends as `Aborted`. Catches a socket that never closes, and a time counted from an earlier close.
#[test]
fn a_close_waits_for_5_seconds_at_most() {
    let mut client = connected(Client::default().of_sys_socket(true));
    assert!(take(&mut client, 1, 14).is_some());
    let off = inputs(3, false, 1, 14);
    assert!(client.close_waits(&off, 100));
    assert!(!client.close_waits(&inputs(4, true, 1, 14), 3_000), "on");
    assert!(client.close_waits(&off, 4_000));
    assert!(client.close_waits(&off, 8_999));
    assert!(!client.close_waits(&off, 9_000));
    assert_eq!(client.order(&off), Order::Close);
    assert_eq!(client.write(&off, 0).error_id, Cause::Aborted);
    assert_eq!(client.sending(), 0);
}

/// Nothing to wait for: a block without sends, one that is still connecting, and a block of the Comm
/// library, whose send in progress ends as `Aborted` at once (§4 item 1). Catches a close put off
/// for no reason, and the rule taken over by the Comm library's blocks.
#[test]
fn a_close_without_sends_and_a_comm_blocks_close_do_not_wait() {
    let off = inputs(2, false, 0, 0);
    let mut client = connected(Client::default().of_sys_socket(true));
    assert!(!client.close_waits(&off, 0));
    assert_eq!(client.order(&off), Order::Close);

    let mut connecting = Client::default().of_sys_socket(true);
    assert!(connecting.started(&inputs(1, true, 0, 0)));
    connecting.order(&inputs(1, true, 0, 0));
    assert!(!connecting.close_waits(&inputs(2, false, 1, 14), 0));

    let mut comm = connected(Client::default());
    assert!(take(&mut comm, 1, 14).is_some());
    let off = inputs(2, false, 1, 14);
    assert!(!comm.close_waits(&off, 0));
    assert_eq!(comm.order(&off), Order::Close);
    assert_eq!(comm.write(&off, 0).error_id, Cause::Aborted);
}
