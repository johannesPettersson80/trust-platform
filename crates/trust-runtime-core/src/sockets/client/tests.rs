//! Specification 49 §4 and §9: each expected value is worked out by hand from the section's rules,
//! for a block whose `Host` is `10.0.0.5` and `Port` 2000. Each test names the wrong behaviour it
//! catches.

use super::*;
use alloc::string::ToString;
use core::net::Ipv4Addr;

/// The ends of a connection to the block's server.
const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 50_312)),
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 5), 2000),
};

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

/// A block called once, switched on and connected.
fn connected() -> Client {
    let mut client = Client::default();
    let first = inputs(1, true, 0, 0);
    assert!(client.started(&first));
    client.order(&first);
    client.note(Event::Connected(ENDS));
    client
}

/// Catches a block that connects before the program calls it (§4 item 1), or that forgets it was
/// called once its count of calls wraps.
#[test]
fn before_its_first_call_a_block_does_nothing() {
    let mut client = Client::default();
    assert!(!client.started(&inputs(0, true, 0, 0)));
    assert!(client.started(&inputs(1, true, 0, 0)));
    assert!(client.started(&inputs(0, true, 0, 0)), "the count wrapped");
}

/// Catches a block that does not connect anew after `Host` or `Port` changed, connects again
/// while nothing changed, or keeps its connection after `Enable` went FALSE (§4 item 1).
#[test]
fn enable_connects_and_a_change_of_address_connects_anew() {
    let mut client = Client::default();
    let on = inputs(1, true, 0, 0);
    let to = |port| Order::Connect {
        host: "10.0.0.5".to_string(),
        port,
    };
    assert_eq!(client.order(&on), to(2000));
    assert_eq!(client.write(&on, 0).state, LinkState::Connecting);
    assert_eq!(client.order(&on), Order::Keep);
    let other_port = Inputs {
        port: 2001,
        ..on.clone()
    };
    assert_eq!(client.order(&other_port), to(2001));
    let other_host = Inputs {
        host: "10.0.0.6".to_string(),
        ..other_port
    };
    assert_eq!(
        client.order(&other_host),
        Order::Connect {
            host: "10.0.0.6".to_string(),
            port: 2001
        }
    );
    let off = inputs(2, false, 0, 0);
    assert_eq!(client.order(&off), Order::Close);
    assert_eq!(client.write(&off, 0).state, LinkState::Disabled);
    assert_eq!(client.order(&off), Order::Keep);
}

/// Catches a block switched off from its first call that shows another state than `Disabled`
/// (§9).
#[test]
fn a_block_switched_off_from_its_first_call_is_disabled() {
    let mut client = Client::default();
    let off = inputs(1, false, 0, 0);
    assert_eq!(client.order(&off), Order::Keep);
    let outputs = client.write(&off, 0);
    assert_eq!(
        (outputs.state, outputs.connected),
        (LinkState::Disabled, false)
    );
}

/// Catches a failed block that shows `Connecting` while it tries again, an error that a connection
/// does not end, and a `LastError` that a connection clears (§4: `Error`, `ErrorID`, `LastError`;
/// §9: `Failed` until it connects again).
#[test]
fn a_failed_attempt_shows_failed_until_it_connects_again() {
    let mut client = Client::default();
    let on = inputs(1, true, 0, 0);
    client.order(&on);
    client.note(Event::Failed(Failure::refused("10.0.0.5", 2000)));
    let failed = client.write(&on, 0);
    assert_eq!(
        (
            failed.state,
            failed.connected,
            failed.error,
            failed.error_id,
            failed.last_error.as_str()
        ),
        (
            LinkState::Failed,
            false,
            true,
            Cause::Refused,
            "connection refused by 10.0.0.5:2000"
        )
    );
    client.note(Event::Failed(Failure::refused("10.0.0.5", 2000)));
    assert_eq!(
        client.write(&inputs(2, true, 0, 0), 0).state,
        LinkState::Failed
    );
    client.note(Event::Connected(ENDS));
    let open = client.write(&inputs(3, true, 0, 0), 0);
    assert_eq!(
        (
            open.state,
            open.connected,
            open.error,
            open.error_id,
            open.last_error.as_str()
        ),
        (
            LinkState::Connected,
            true,
            false,
            Cause::None,
            "connection refused by 10.0.0.5:2000"
        )
    );
}

/// Catches a link's latest error whose cause a connection clears, as it clears `ErrorID`, so that
/// the kept `LastError` would stand without its cause and what to check; and a later failure that
/// leaves the earlier cause standing (§7: a latest error keeps its cause after the block recovers).
#[test]
fn the_latest_error_keeps_its_cause_after_the_block_recovers() {
    let mut client = Client::default();
    let on = inputs(1, true, 0, 0);
    client.order(&on);
    assert_eq!(
        (client.last_cause(), client.last_error()),
        (Cause::None, "")
    );
    client.note(Event::Failed(Failure::refused("10.0.0.5", 2000)));
    client.write(&on, 0);
    client.note(Event::Connected(ENDS));
    let open = client.write(&inputs(2, true, 0, 0), 0);
    assert_eq!(
        (open.error_id, client.last_cause(), client.last_error()),
        (
            Cause::None,
            Cause::Refused,
            "connection refused by 10.0.0.5:2000"
        )
    );
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    client.write(&inputs(3, true, 0, 0), 0);
    assert_eq!(
        (client.last_cause(), client.last_error()),
        (Cause::ClosedByPeer, "closed by 10.0.0.5:2000")
    );
}

/// Catches `Busy` that ends before the send is done, `Done` that shows for more than one write,
/// and a send done that leaves an earlier error standing (§4 item 4).
#[test]
fn busy_holds_until_the_send_is_done_and_done_shows_for_one_write() {
    let mut client = connected();
    let refused = inputs(2, true, 1, 11);
    assert_eq!(
        client.take_request(&refused, || Ok(10)),
        Some(Request::Settled)
    );
    let request = inputs(3, true, 2, 4);
    assert_eq!(
        client.take_request(&request, || Ok(10)),
        Some(Request::Send { id: 0, len: 4 })
    );
    assert_eq!(client.take_request(&request, || Ok(10)), None);
    let sending = client.write(&request, 0);
    assert_eq!(
        (sending.busy, sending.done, sending.error_id),
        (true, false, Cause::TxLengthTooLarge)
    );
    client.note(Event::Sent(0));
    let done = client.write(&inputs(4, true, 2, 4), 0);
    assert_eq!(
        (done.busy, done.done, done.error, done.error_id),
        (false, true, false, Cause::None)
    );
    let after = client.write(&inputs(5, true, 2, 4), 0);
    assert_eq!((after.busy, after.done), (false, false));
}

/// Catches a refusal under another cause than the first that applies, in the order of §4 item 4:
/// a send in progress, no open connection, a `TxBuffer` out of reach, a `TxLength` larger than
/// `TxBuffer`.
#[test]
fn the_send_refusals_come_in_their_order() {
    // A send in progress comes first, whatever else applies.
    let mut busy = connected();
    assert!(matches!(
        busy.take_request(&inputs(2, true, 1, 4), || Ok(10)),
        Some(Request::Send { .. })
    ));
    assert_eq!(
        busy.take_request(&inputs(3, true, 2, 99), || Err(OutOfReach::Null)),
        Some(Request::Settled)
    );
    let shown = busy.write(&inputs(3, true, 2, 99), 0);
    assert_eq!(
        (shown.busy, shown.error_id, shown.last_error.as_str()),
        (
            true,
            Cause::SendBusy,
            "send refused: the previous send is busy"
        )
    );
    // No open connection comes before the buffer and the length.
    let mut closed = Client::default();
    closed.order(&inputs(1, true, 0, 0));
    assert_eq!(
        closed.take_request(&inputs(1, true, 1, 99), || Err(OutOfReach::Null)),
        Some(Request::Settled)
    );
    let shown = closed.write(&inputs(1, true, 1, 99), 0);
    assert_eq!(
        (shown.busy, shown.error_id, shown.last_error.as_str()),
        (false, Cause::NotConnected, "send refused: not connected")
    );
    // A buffer out of reach comes before the length.
    let mut unreachable = connected();
    unreachable.take_request(&inputs(2, true, 1, 99), || Err(OutOfReach::Null));
    let shown = unreachable.write(&inputs(2, true, 1, 99), 0);
    assert_eq!(
        (shown.error_id, shown.last_error.as_str()),
        (Cause::NoBuffer, "no TxBuffer: its reference is NULL")
    );
    // Then the length.
    let mut long = connected();
    long.take_request(&inputs(2, true, 1, 11), || Ok(10));
    let shown = long.write(&inputs(2, true, 1, 11), 0);
    assert_eq!(
        (
            shown.busy,
            shown.error,
            shown.error_id,
            shown.last_error.as_str()
        ),
        (
            false,
            true,
            Cause::TxLengthTooLarge,
            "send refused: TxLength 11 exceeds TxBuffer (10 bytes)"
        )
    );
}

/// Catches a `TxLength` of 0 that sends, stays busy or is refused (§4 item 4).
#[test]
fn a_tx_length_of_0_is_done_at_once() {
    let mut client = connected();
    assert_eq!(
        client.take_request(&inputs(2, true, 1, 0), || Ok(10)),
        Some(Request::Settled)
    );
    let shown = client.write(&inputs(2, true, 1, 0), 0);
    assert_eq!((shown.busy, shown.done, shown.error), (false, true, false));
    assert!(!client.write(&inputs(3, true, 1, 0), 0).done);
}

/// Catches a send that goes on after `Enable` went FALSE or the address changed, a send aborted
/// under another text, and a late report of the aborted send taken for the block's (§4 item 1).
#[test]
fn a_change_of_enable_or_address_during_a_send_aborts_it() {
    let mut off = connected();
    off.take_request(&inputs(2, true, 1, 4), || Ok(10));
    let switched_off = inputs(3, false, 1, 4);
    assert_eq!(off.order(&switched_off), Order::Close);
    off.note(Event::Sent(0));
    let shown = off.write(&switched_off, 0);
    assert_eq!(
        (
            shown.busy,
            shown.done,
            shown.error_id,
            shown.last_error.as_str(),
            shown.state
        ),
        (
            false,
            false,
            Cause::Aborted,
            "send aborted: Enable went FALSE",
            LinkState::Disabled
        )
    );

    let mut moved = connected();
    moved.take_request(&inputs(2, true, 1, 4), || Ok(10));
    let elsewhere = Inputs {
        port: 2001,
        ..inputs(3, true, 1, 4)
    };
    assert!(matches!(moved.order(&elsewhere), Order::Connect { .. }));
    let shown = moved.write(&elsewhere, 0);
    assert_eq!(
        (
            shown.busy,
            shown.error_id,
            shown.last_error.as_str(),
            shown.state
        ),
        (
            false,
            Cause::Aborted,
            "send aborted: Host or Port changed",
            LinkState::Connecting
        )
    );
}

/// Catches a send that the connection's end interrupts shown as busy or done, or under another
/// cause than the connection's (§4 item 4).
#[test]
fn a_send_the_connections_end_interrupts_ends_with_its_cause() {
    let mut client = connected();
    client.take_request(&inputs(2, true, 1, 4), || Ok(10));
    let lost = Failure::connection_lost("10.0.0.5", 2000, "Connection reset by peer");
    client.note(Event::SendFailed(0, lost.clone()));
    client.note(Event::Ended(lost, Carried::default()));
    let shown = client.write(&inputs(3, true, 1, 4), 0);
    assert_eq!(
        (
            shown.busy,
            shown.done,
            shown.connected,
            shown.error_id,
            shown.state
        ),
        (
            false,
            false,
            false,
            Cause::ConnectionLost,
            LinkState::Failed
        )
    );
}

/// The connection ended between the scan that saw it open and the scan's send: the send never
/// reached it, and only the end is reported. Catches `Busy` held until the next connection, and a
/// send that then goes out on it, outside the session it was meant for (§4 item 4).
#[test]
fn a_connections_end_alone_ends_the_send_in_progress() {
    let mut client = connected();
    let request = client.take_request(&inputs(2, true, 1, 4), || Ok(10));
    assert_eq!(request, Some(Request::Send { id: 0, len: 4 }));
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    let shown = client.write(&inputs(2, true, 1, 4), 0);
    assert_eq!(
        (shown.busy, shown.done, shown.error_id),
        (false, false, Cause::ClosedByPeer)
    );
    assert_eq!(client.sending(), 0);
    client.note(Event::Connected(ENDS));
    client.note(Event::Sent(0));
    let shown = client.write(&inputs(3, true, 1, 4), 0);
    assert_eq!((shown.busy, shown.done), (false, false), "a stale report");
}

/// The program asked for a send while the block showed `Connected`, and the connection ended
/// before the runtime took the request: the request ends with the end's cause, as a send that the
/// end interrupts does. Once a write has shown the end, a request is refused with `NotConnected`.
/// Catches `NotConnected` in place of the end's cause, which hides why the connection ended from a
/// program that sends only while `Connected` (§4 item 4).
#[test]
fn a_request_made_while_connected_showed_ends_with_the_cause_of_the_end_that_followed() {
    let mut client = connected();
    assert!(client.write(&inputs(1, true, 0, 0), 0).connected);
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    assert_eq!(
        client.take_request(&inputs(2, true, 1, 3), || Ok(10)),
        Some(Request::Settled)
    );
    let shown = client.write(&inputs(2, true, 1, 3), 0);
    assert_eq!(
        (
            shown.connected,
            shown.busy,
            shown.done,
            shown.error,
            shown.error_id,
            shown.last_error.as_str(),
            shown.state
        ),
        (
            false,
            false,
            false,
            true,
            Cause::ClosedByPeer,
            "closed by 10.0.0.5:2000",
            LinkState::Failed
        )
    );
    client.take_request(&inputs(3, true, 2, 3), || Ok(10));
    let shown = client.write(&inputs(3, true, 2, 3), 0);
    assert_eq!(
        (shown.error_id, shown.last_error.as_str()),
        (Cause::NotConnected, "send refused: not connected")
    );

    // A connection that opened and ended after a write that showed none: the program asked
    // without `Connected`, and its request is refused.
    let mut late = Client::default();
    let first = inputs(1, true, 0, 0);
    assert!(late.started(&first));
    late.order(&first);
    assert!(!late.write(&first, 0).connected);
    late.note(Event::Connected(ENDS));
    late.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    late.take_request(&inputs(2, true, 1, 3), || Ok(10));
    assert_eq!(
        late.write(&inputs(2, true, 1, 3), 0).error_id,
        Cause::NotConnected
    );
}

/// §4 item 2: a client block whose connection was lost connected again before the next write, as a
/// block with a short `RetryTime` does in a long scan. The write shows the lost connection,
/// `Failed`, and the next one the new connection. Catches a program that asks a device on a new
/// connection without its protocol's opening, since it never saw `Connected` go FALSE.
#[test]
fn a_lost_connection_shows_before_the_one_that_replaced_it() {
    let mut client = connected();
    assert!(client.write(&inputs(1, true, 0, 0), 0).connected);
    client.note(Event::Ended(
        Failure::connection_lost("10.0.0.5", 2000, "Connection reset by peer"),
        Carried::default(),
    ));
    client.note(Event::Connected(ENDS));
    let shown = client.write(&inputs(2, true, 0, 0), 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (false, Cause::ConnectionLost, LinkState::Failed)
    );
    let shown = client.write(&inputs(3, true, 0, 0), 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (true, Cause::None, LinkState::Connected)
    );
}

/// §4 items 2 and 4: a connection was lost, and the attempt after it was refused before the next
/// write. That write shows the lost connection with its last 3 bytes, and the program's request ends
/// with it; the write after it shows the refused attempt. Catches a program that is told of a refused
/// connection when the one it used was lost, or that loses the last bytes of the one it used.
#[test]
fn a_lost_connection_shows_before_the_attempt_that_failed_after_it() {
    let mut client = connected();
    assert!(client.write(&inputs(1, true, 0, 0), 0).connected);
    client.note(Event::Ended(
        Failure::connection_lost("10.0.0.5", 2000, "Connection reset by peer"),
        Carried::default(),
    ));
    client.note(Event::Failed(Failure::refused("10.0.0.5", 2000)));
    let asked = inputs(2, true, 1, 4);
    let request = client.take_request(&asked, || Ok(10));
    assert_eq!(request, Some(Request::Settled));
    assert!(!client.holds_bytes(), "they are the lost connection's");
    let shown = client.write(&asked, 3);
    assert_eq!(
        (shown.connected, shown.received, shown.error_id, shown.state),
        (false, 3, Cause::ConnectionLost, LinkState::Failed)
    );
    let shown = client.write(&inputs(3, true, 1, 4), 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (false, Cause::Refused, LinkState::Failed)
    );
}

/// §4 item 2, §9: a connection ended while the program did not call the block, and its next call
/// switches the block off. The write shows why the connection ended, and the block as `Disabled`.
/// Catches a block that shows `Failed` although the program has switched it off.
#[test]
fn a_connections_end_shows_in_a_block_that_was_switched_off_since() {
    let mut client = connected();
    assert!(client.write(&inputs(1, true, 0, 0), 0).connected);
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    let off = inputs(2, false, 0, 0);
    assert_eq!(client.order(&off), Order::Close);
    let shown = client.write(&off, 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (false, Cause::ClosedByPeer, LinkState::Disabled)
    );
}

/// Catches a write of a block the program has not called since the last write, which would
/// overwrite what the program has not seen (§4 item 2).
#[test]
fn the_runtime_writes_only_a_block_called_since_the_last_write() {
    let mut client = Client::default();
    let first = inputs(1, true, 0, 0);
    assert!(client.called(&first));
    client.write(&first, 0);
    assert!(!client.called(&first));
    assert!(client.called(&inputs(2, true, 0, 0)));
}

/// Catches the requests of an instance started anew, whose count starts again at 0, taken for
/// four thousand million refusals.
#[test]
fn a_count_of_requests_started_anew_is_followed() {
    let mut client = connected();
    for requests in 1..=3 {
        client.take_request(&inputs(2, true, requests, 0), || Ok(10));
    }
    assert_eq!(
        client.take_request(&inputs(3, true, 1, 0), || Ok(10)),
        Some(Request::Settled)
    );
    assert_eq!(client.take_request(&inputs(3, true, 1, 0), || Ok(10)), None);
    let shown = client.write(&inputs(3, true, 1, 0), 0);
    assert_eq!((shown.done, shown.error), (true, false));
}

/// Catches an `RxBuffer` out of reach that the block does not report (§4 item 5).
#[test]
fn an_rx_buffer_out_of_reach_shows_no_buffer() {
    let mut client = connected();
    client.rx_out_of_reach(OutOfReach::AreaKeepsNothing);
    let shown = client.write(&inputs(2, true, 0, 0), 0);
    assert_eq!(
        (shown.error, shown.error_id, shown.last_error.as_str()),
        (
            true,
            Cause::NoBuffer,
            "no RxBuffer: its variable keeps no value between the scans"
        )
    );
}

/// Catches a report of a connection the block no longer has, from before it was switched off,
/// taken for the block's own.
#[test]
fn a_switched_off_block_ignores_its_old_connections_reports() {
    let mut client = connected();
    let off = inputs(2, false, 0, 0);
    client.order(&off);
    client.note(Event::Connected(ENDS));
    client.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.5", 2000),
        Carried::default(),
    ));
    let shown = client.write(&off, 0);
    assert_eq!(
        (shown.state, shown.connected, shown.error),
        (LinkState::Disabled, false, false)
    );
}

/// Catches a block written after an online change before the program called it in the new
/// program, whose buffers are out of reach until that call (§4 items 2 and 6).
#[test]
fn after_an_online_change_a_block_is_written_once_called_again() {
    let mut client = connected();
    client.write(&inputs(7, true, 0, 0), 0);
    client.program_changed(7);
    assert!(!client.called(&inputs(7, true, 0, 0)));
    assert!(client.called(&inputs(8, true, 0, 0)));
}

/// A request noted in the scan before an online change waits for the block's next call in the
/// new program, whose in-out members are bound only by that call. Catches the request refused
/// with `NoBuffer`, which §4 item 5 gives only for a block called since the change, and a request
/// that waits on after that call (§4 items 5 and 6).
#[test]
fn after_an_online_change_a_request_waits_for_the_next_call() {
    let mut client = connected();
    client.write(&inputs(7, true, 0, 0), 0);
    client.program_changed(7);
    let pending = inputs(7, true, 1, 4);
    let request = client.take_request(&pending, || panic!("TxBuffer looked at before the call"));
    assert_eq!(request, None);
    let called = inputs(8, true, 1, 4);
    assert_eq!(
        client.take_request(&called, || Ok(10)),
        Some(Request::Send { id: 0, len: 4 })
    );
    let shown = client.write(&called, 0);
    assert_eq!((shown.busy, shown.error), (true, false));
    assert_eq!(
        client.take_request(&inputs(9, true, 2, 4), || Ok(10)),
        Some(Request::Settled),
        "SendBusy"
    );
}

/// Catches a `TxBuffer` looked at before the checks that come first, a send in progress and no
/// open connection, which a buffer out of reach would then hide (§4 item 4).
#[test]
fn the_tx_buffer_is_looked_at_only_after_the_first_two_checks() {
    let mut closed = Client::default();
    closed.order(&inputs(1, true, 0, 0));
    let request = closed.take_request(&inputs(1, true, 1, 4), || {
        panic!("TxBuffer looked at without an open connection")
    });
    assert_eq!(request, Some(Request::Settled));
}
