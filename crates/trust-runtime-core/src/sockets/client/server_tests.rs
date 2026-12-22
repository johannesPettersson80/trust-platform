//! Specification 49 §5: a `Comm.TcpServer`'s rules. Each expected value is worked out by hand from
//! the section's rules, for a block on every interface and `Port` 2000 whose client is
//! `10.0.0.9:51000`. Each test names the wrong behaviour it catches.

use super::*;
use alloc::string::ToString;
use core::net::Ipv4Addr;

/// The server's client.
const CLIENT: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 9), 51_000);

/// The ends of the client's connection: this computer's port 2000 and the client.
const ENDS: Ends = Ends {
    local: Some(SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 2), 2000)),
    peer: CLIENT,
};

/// The block's inputs after `calls` calls, switched on or off, on `local_host` and `port`, having
/// noted `requests` send requests, the last for `tx_length` bytes.
fn inputs(
    calls: u32,
    enable: bool,
    local_host: &str,
    port: u16,
    requests: u32,
    tx_length: u32,
) -> Inputs {
    Inputs {
        calls,
        enable,
        host: local_host.to_string(),
        port,
        requests,
        tx_length,
    }
}

/// The block after `calls` calls, switched on on every interface and port 2000, with no request.
fn on(calls: u32) -> Inputs {
    inputs(calls, true, "", 2000, 0, 0)
}

/// A server called once, switched on, listening, with a client.
fn serving() -> Client {
    let mut server = Client::server();
    let first = on(1);
    assert!(server.started(&first));
    server.order(&first);
    server.note(Event::Listening);
    server.note(Event::Connected(ENDS));
    server
}

/// Catches a server that connects instead of listening, that shows another state than
/// `Connecting` while it listens without a client (§5 items 1 and 3), or that keeps listening
/// after `Enable` went FALSE.
#[test]
fn a_server_listens_on_its_address_and_stops_when_switched_off() {
    let mut server = Client::server();
    let first = on(1);
    assert!(server.started(&first));
    assert_eq!(
        server.order(&first),
        Order::Listen {
            host: String::new(),
            port: 2000
        }
    );
    server.note(Event::Listening);
    let outputs = server.write(&first, 0);
    assert_eq!(
        (
            outputs.state,
            outputs.connected,
            outputs.client,
            outputs.error
        ),
        (LinkState::Connecting, false, None, false)
    );
    assert_eq!(server.order(&on(2)), Order::Keep);
    let off = inputs(3, false, "", 2000, 0, 0);
    assert_eq!(server.order(&off), Order::Close);
    assert_eq!(server.write(&off, 0).state, LinkState::Disabled);
}

/// Catches a server that keeps its client's address after the connection ended, that shows
/// `Failed` as a `TcpClient` does instead of listening again, that does not show how the
/// connection ended, whose error a port that listens already ends, or whose error outlasts the
/// next client (§5 item 2).
#[test]
fn a_clients_end_shows_how_it_ended_and_the_server_listens_again() {
    let mut server = serving();
    let outputs = server.write(&on(2), 0);
    assert_eq!(
        (
            outputs.connected,
            outputs.client,
            outputs.state,
            outputs.error
        ),
        (true, Some(CLIENT), LinkState::Connected, false)
    );
    server.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.9", 51_000),
        Carried::default(),
    ));
    let outputs = server.write(&on(3), 0);
    assert_eq!(
        (outputs.connected, outputs.client, outputs.state),
        (false, None, LinkState::Connecting)
    );
    assert_eq!(
        (outputs.error, outputs.error_id),
        (true, Cause::ClosedByPeer)
    );
    assert_eq!(outputs.last_error, "closed by 10.0.0.9:51000");
    // Another block joining the port, which listens already, leaves the error (§5 item 2).
    server.note(Event::Listening);
    assert_eq!(server.write(&on(4), 0).error_id, Cause::ClosedByPeer);
    // The next client ends the error, and `LastError` keeps its text (§4, §5 item 2).
    server.note(Event::Connected(ENDS));
    let outputs = server.write(&on(5), 0);
    assert_eq!(
        (outputs.connected, outputs.error, outputs.error_id),
        (true, false, Cause::None)
    );
    assert_eq!(outputs.last_error, "closed by 10.0.0.9:51000");
}

/// The program asked to send to its client while the block showed `Connected`, and the client left
/// before the runtime took the request: the request ends with how the client's connection ended,
/// and the server listens on. Catches `NotConnected` in place of the end's cause (§4 item 4, §5
/// item 2).
#[test]
fn a_request_made_while_the_client_showed_ends_with_how_the_client_left() {
    let mut server = serving();
    assert!(server.write(&on(2), 0).connected);
    server.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.9", 51_000),
        Carried::default(),
    ));
    let asked = inputs(3, true, "", 2000, 1, 3);
    assert_eq!(
        server.take_request(&asked, || Ok(10)),
        Some(Request::Settled)
    );
    let outputs = server.write(&asked, 0);
    assert_eq!(
        (
            outputs.connected,
            outputs.busy,
            outputs.error_id,
            outputs.last_error.as_str(),
            outputs.state
        ),
        (
            false,
            false,
            Cause::ClosedByPeer,
            "closed by 10.0.0.9:51000",
            LinkState::Connecting
        )
    );
}

/// The client that comes after the first: at 10.0.0.7, port 51,001.
const NEXT: Ends = Ends {
    local: ENDS.local,
    peer: SocketAddrV4::new(Ipv4Addr::new(10, 0, 0, 7), 51_001),
};

/// The client of [`serving`] closes its connection.
fn first_client_closes(server: &mut Client) {
    server.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.9", 51_000),
        Carried::default(),
    ));
}

/// Whether the write shows the end of the first client and nothing else: no client, no send, and
/// `ClosedByPeer` with the first client's address.
fn assert_first_clients_end(outputs: &Outputs) {
    assert_eq!((outputs.connected, outputs.client), (false, None));
    assert_eq!((outputs.busy, outputs.done), (false, false));
    assert_eq!(
        (outputs.error, outputs.error_id),
        (true, Cause::ClosedByPeer)
    );
    assert_eq!(outputs.last_error, "closed by 10.0.0.9:51000");
    assert_eq!(outputs.state, LinkState::Connecting);
}

/// §4 item 2, §5 item 2: the client left and the next one came between two writes. The first write
/// shows the end of the first client, the second write the next client, without an error, and the
/// write after that a client that came when two others had come and gone unseen, each after the
/// end of the one that was shown. Catches a block that goes from one client to the next without a
/// falling edge of `Connected`, so that the program's protocol goes on with the wrong one, and the
/// end of a client that no write showed in place of the end of the one it showed.
#[test]
fn the_end_of_a_client_shows_before_the_next_client() {
    let mut server = serving();
    assert_eq!(server.write(&on(2), 0).client, Some(CLIENT));
    first_client_closes(&mut server);
    server.note(Event::Connected(NEXT));
    assert!(server.holds_bytes());
    assert_first_clients_end(&server.write(&on(3), 0));
    assert!(!server.holds_bytes());
    let shown = server.write(&on(4), 5);
    assert_eq!((shown.connected, shown.client), (true, Some(NEXT.peer)));
    assert_eq!((shown.received, shown.error), (5, false));
    assert_eq!(shown.last_error, "closed by 10.0.0.9:51000", "it is kept");

    let mut server = serving();
    server.write(&on(2), 0);
    first_client_closes(&mut server);
    server.note(Event::Connected(NEXT));
    server.note(Event::Ended(
        Failure::connection_lost("10.0.0.7", 51_001, "Connection reset by peer"),
        Carried::default(),
    ));
    server.note(Event::Connected(ENDS));
    assert_first_clients_end(&server.write(&on(3), 0));
    assert_eq!(server.write(&on(4), 0).client, Some(CLIENT));
}

/// §4 items 2 and 4: a send was in progress when the client left, and the next client came before
/// the next write. The write shows that the send ended, with `Error` and the end's cause. Catches a
/// send that ends without `Done` and without `Error`, for which the program waits for ever.
#[test]
fn a_send_that_a_clients_end_interrupts_shows_its_error_before_the_next_client() {
    let mut server = serving();
    server.write(&on(2), 0);
    let asked = inputs(3, true, "", 2000, 1, 4);
    let request = server.take_request(&asked, || Ok(10));
    assert_eq!(request, Some(Request::Send { id: 0, len: 4 }));
    assert!(server.write(&asked, 0).busy);
    first_client_closes(&mut server);
    server.note(Event::Connected(NEXT));
    let again = inputs(4, true, "", 2000, 1, 4);
    assert_eq!(server.take_request(&again, || Ok(10)), None);
    assert_first_clients_end(&server.write(&again, 0));
}

/// §4 item 2: a send was in progress when the client left. Before the next write another client
/// came, sent 2 bytes and left too, and the port could not listen for a while. The write still shows
/// the end of the client that the program saw, which is why its send failed, and brings none of the
/// other's bytes; the write after it brings them. Catches an end that something after it hides, so
/// that the send ends without `Done` and without `Error`, and bytes that the program takes for the
/// last ones of the client it saw.
#[test]
fn the_end_of_a_client_shows_whatever_came_after_it() {
    let mut server = serving();
    server.write(&on(2), 0);
    let asked = inputs(3, true, "", 2000, 1, 4);
    server.take_request(&asked, || Ok(10));
    assert!(server.write(&asked, 0).busy);
    first_client_closes(&mut server);
    server.note(Event::Connected(NEXT));
    server.note(Event::Ended(
        Failure::closed_by_peer("10.0.0.7", 51_001),
        Carried::default(),
    ));
    server.note(Event::Failed(Failure::port_in_use(2000)));
    server.note(Event::Listening);
    assert!(server.holds_bytes());
    assert_first_clients_end(&server.write(&on(4), 0));
    assert!(!server.holds_bytes());
    let later = server.write(&on(5), 2);
    assert_eq!(
        (later.connected, later.received, later.error, later.state),
        (false, 2, false, LinkState::Connecting)
    );
}

/// §4 item 4: the program asked for two sends in a scan that showed it the first client, which had
/// left by the next one. Whether the next client is there already or comes a scan later, it gets
/// neither: both end with the first client's end. What the program asks once it has been shown the
/// next client goes to that one, as send 0. Catches an answer that reaches the wrong client.
#[test]
fn what_a_program_asks_of_a_client_that_left_never_reaches_the_next_one() {
    for next_is_there in [true, false] {
        let mut server = serving();
        server.write(&on(2), 0);
        first_client_closes(&mut server);
        if next_is_there {
            server.note(Event::Connected(NEXT));
        }
        let asked = inputs(3, true, "", 2000, 2, 4);
        let request = server.take_request(&asked, || Ok(10));
        assert_eq!(request, Some(Request::Settled), "{next_is_there}");
        assert_first_clients_end(&server.write(&asked, 0));
        if !next_is_there {
            server.note(Event::Connected(NEXT));
        }
        let seen = inputs(4, true, "", 2000, 2, 4);
        assert_eq!(
            server.take_request(&seen, || Ok(10)),
            None,
            "{next_is_there}"
        );
        assert_eq!(server.write(&seen, 0).client, Some(NEXT.peer));
        let request = server.take_request(&inputs(5, true, "", 2000, 3, 4), || Ok(10));
        assert_eq!(request, Some(Request::Send { id: 0, len: 4 }));
    }
}

/// Catches a server that does not show a failure to listen, that stays `Failed` once it listens
/// again, or whose error outlasts the failure (§5 item 1).
#[test]
fn a_server_that_cannot_listen_fails_until_it_listens_again() {
    let mut server = Client::server();
    let first = on(1);
    assert!(server.started(&first));
    server.order(&first);
    server.note(Event::Failed(Failure::port_in_use(2000)));
    let outputs = server.write(&first, 0);
    assert_eq!(
        (outputs.state, outputs.error, outputs.error_id),
        (LinkState::Failed, true, Cause::PortInUse)
    );
    assert_eq!(outputs.last_error, "port 2000 is in use");
    server.note(Event::Listening);
    let outputs = server.write(&on(2), 0);
    assert_eq!(
        (outputs.state, outputs.error, outputs.error_id),
        (LinkState::Connecting, false, Cause::None)
    );
    assert_eq!(outputs.last_error, "port 2000 is in use");
}

/// Catches a listening failure shown by a block that serves a client, whose connection stays
/// open (§5 item 1).
#[test]
fn a_listening_failure_leaves_a_block_with_a_client_serving_it() {
    let mut server = serving();
    server.note(Event::Failed(Failure::port_in_use(2000)));
    let outputs = server.write(&on(2), 0);
    assert_eq!(
        (
            outputs.state,
            outputs.connected,
            outputs.client,
            outputs.error
        ),
        (LinkState::Connected, true, Some(CLIENT), false)
    );
}

/// Catches a server whose send a change of `LocalHost` or `Port` aborts with a client's words
/// (`Host or Port changed`), that keeps its client on the new address, or whose send goes on
/// (§5 item 2, §7).
#[test]
fn a_change_of_local_host_or_port_closes_the_client_and_aborts_the_send() {
    let aborted_by_change = "send aborted: LocalHost or Port changed";
    for (changed, order, text) in [
        (
            inputs(3, true, "", 2001, 1, 4),
            Order::Listen {
                host: String::new(),
                port: 2001,
            },
            aborted_by_change,
        ),
        (
            inputs(3, true, "10.0.0.2", 2000, 1, 4),
            Order::Listen {
                host: "10.0.0.2".to_string(),
                port: 2000,
            },
            aborted_by_change,
        ),
        (
            inputs(3, false, "", 2000, 1, 4),
            Order::Close,
            "send aborted: Enable went FALSE",
        ),
    ] {
        let mut server = serving();
        let asking = inputs(2, true, "", 2000, 1, 4);
        assert_eq!(
            server.take_request(&asking, || Ok(8)),
            Some(Request::Send { id: 0, len: 4 })
        );
        assert_eq!(server.order(&changed), order);
        let outputs = server.write(&changed, 0);
        assert_eq!(
            (outputs.busy, outputs.connected, outputs.client),
            (false, false, None)
        );
        assert_eq!((outputs.error, outputs.error_id), (true, Cause::Aborted));
        assert_eq!(outputs.last_error, text);
    }
}

/// Catches a `TcpClient` that shows a client's address, which only a server has, that takes a
/// server's listening for its own recovery, or that listens again after its connection ended
/// (§4, §5).
#[test]
fn a_client_block_shows_no_client_and_ignores_listening() {
    let host = "10.0.0.5";
    let mut client = Client::default();
    let first = inputs(1, true, host, 2000, 0, 0);
    assert!(client.started(&first));
    assert_eq!(
        client.order(&first),
        Order::Connect {
            host: host.to_string(),
            port: 2000
        }
    );
    client.note(Event::Failed(Failure::refused(host, 2000)));
    client.note(Event::Listening);
    let outputs = client.write(&first, 0);
    assert_eq!((outputs.state, outputs.error), (LinkState::Failed, true));
    client.note(Event::Connected(ENDS));
    let outputs = client.write(&inputs(2, true, host, 2000, 0, 0), 0);
    assert_eq!((outputs.connected, outputs.client), (true, None));
    client.note(Event::Ended(
        Failure::closed_by_peer(host, 2000),
        Carried::default(),
    ));
    let outputs = client.write(&inputs(3, true, host, 2000, 0, 0), 0);
    assert_eq!(outputs.state, LinkState::Failed);
}
