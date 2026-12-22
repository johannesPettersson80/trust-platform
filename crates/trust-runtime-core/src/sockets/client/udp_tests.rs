//! Specification 49 §6: a `Comm.UdpSocket`'s rules that it shares with the TCP blocks. Each
//! expected value is worked out by hand from the section's rules, for a socket on every interface
//! and `LocalPort` 5005. Each test names the wrong behaviour it catches.

use super::*;
use alloc::string::ToString;
use core::net::Ipv4Addr;

/// Where the socket receives once open: every interface, port 5005.
const LOCAL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 5005);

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

/// A socket called once, switched on on every interface and port 5005, and open.
fn open() -> Client {
    let mut socket = Client::udp();
    let first = inputs(1, true, "", 5005, 0, 0);
    assert!(socket.started(&first));
    socket.order(&first);
    socket.note(Event::Opened(LOCAL));
    socket
}

/// Catches a UDP socket that connects or listens instead of opening a socket on its `LocalHost`
/// and `LocalPort`, that does not show `Connected` once its socket opened (§6 item 1, §9), or that
/// keeps its socket after `Enable` went FALSE.
#[test]
fn a_socket_opens_on_its_local_address_and_closes_when_switched_off() {
    let mut socket = Client::udp();
    assert_eq!(socket.kind(), BlockKind::UdpSocket);
    let first = inputs(1, true, "", 5005, 0, 0);
    assert!(socket.started(&first));
    assert_eq!(
        socket.order(&first),
        Order::Open {
            host: String::new(),
            port: 5005
        }
    );
    assert_eq!(socket.write(&first, 0).state, LinkState::Connecting);
    socket.note(Event::Opened(LOCAL));
    let outputs = socket.write(&inputs(2, true, "", 5005, 0, 0), 0);
    assert!(outputs.connected, "Ready: the socket is open");
    assert_eq!(outputs.state, LinkState::Connected);
    assert_eq!(outputs.client, None);
    let off = inputs(3, false, "", 5005, 0, 0);
    assert_eq!(socket.order(&off), Order::Close);
    let outputs = socket.write(&off, 0);
    assert!(!outputs.connected);
    assert_eq!(outputs.state, LinkState::Disabled);
}

/// Catches a socket whose failure to open does not show `Failed` with its cause until it opens
/// again, or whose socket's end leaves it `Connected` (§6 item 1, §9).
#[test]
fn a_failed_opening_and_an_error_of_the_socket_show_failed() {
    let mut socket = Client::udp();
    let first = inputs(1, true, "", 5005, 0, 0);
    socket.started(&first);
    socket.order(&first);
    socket.note(Event::Failed(Failure::port_in_use(5005)));
    let outputs = socket.write(&first, 0);
    assert_eq!(outputs.state, LinkState::Failed);
    assert!(outputs.error);
    assert_eq!(outputs.error_id, Cause::PortInUse);
    assert_eq!(outputs.last_error, "port 5005 is in use");
    socket.note(Event::Opened(LOCAL));
    let outputs = socket.write(&inputs(2, true, "", 5005, 0, 0), 0);
    assert_eq!(outputs.state, LinkState::Connected);
    assert!(!outputs.error, "the socket opened");
    assert_eq!(
        outputs.last_error, "port 5005 is in use",
        "LastError is kept"
    );
    let reason = Failure::other("receive on every interface, port 5005", "Out of memory");
    socket.note(Event::Ended(reason, Carried::default()));
    let outputs = socket.write(&inputs(3, true, "", 5005, 0, 0), 0);
    assert_eq!(outputs.state, LinkState::Failed);
    assert!(!outputs.connected);
    assert_eq!(outputs.error_id, Cause::Other);
    assert_eq!(
        outputs.last_error,
        "receive on every interface, port 5005: Out of memory"
    );
}

/// §4 item 2, which §6 item 2 follows: a socket that ended by an error of the operating system opened
/// again before the next write. The write shows the end, and the datagram that the program asked for
/// meanwhile ends with its cause; the write after it shows the socket open. Catches a socket whose
/// error the program never sees, and a datagram that is lost without one.
#[test]
fn an_error_of_the_socket_shows_before_the_socket_that_opened_again() {
    let mut socket = open();
    assert!(socket.write(&inputs(1, true, "", 5005, 0, 0), 0).connected);
    let reason = Failure::other("receive on every interface, port 5005", "Out of memory");
    socket.note(Event::Ended(reason, Carried::default()));
    socket.note(Event::Opened(LOCAL));
    let asked = inputs(2, true, "", 5005, 1, 10);
    assert_eq!(
        socket.take_request(&asked, || Ok(10)),
        Some(Request::Settled)
    );
    let shown = socket.write(&asked, 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (false, Cause::Other, LinkState::Failed)
    );
    assert_eq!((shown.busy, shown.done), (false, false));
    let shown = socket.write(&inputs(3, true, "", 5005, 1, 10), 0);
    assert_eq!(
        (shown.connected, shown.error_id, shown.state),
        (true, Cause::None, LinkState::Connected)
    );
}

/// Catches a socket that checks a send's size before the checks of §4 item 4, that lets a
/// datagram larger than 65,507 bytes through, or refuses one of exactly 65,507 (§6 item 3, §7).
#[test]
fn a_datagram_too_large_is_refused_after_the_tcp_checks() {
    let mut socket = open();
    // 70,000 bytes in a TxBuffer of 60,000: the TxBuffer's check comes first.
    let request = socket.take_request(&inputs(2, true, "", 5005, 1, 70_000), || Ok(60_000));
    assert_eq!(request, Some(Request::Settled));
    let outputs = socket.write(&inputs(2, true, "", 5005, 1, 70_000), 0);
    assert_eq!(outputs.error_id, Cause::TxLengthTooLarge);
    assert_eq!(
        outputs.last_error,
        "send refused: TxLength 70000 exceeds TxBuffer (60000 bytes)"
    );
    // 65,508 bytes in a TxBuffer of 70,000: one more than a datagram carries.
    let request = socket.take_request(&inputs(3, true, "", 5005, 2, 65_508), || Ok(70_000));
    assert_eq!(request, Some(Request::Settled));
    let outputs = socket.write(&inputs(3, true, "", 5005, 2, 65_508), 0);
    assert_eq!(outputs.error_id, Cause::DatagramTooLarge);
    assert_eq!(
        outputs.last_error,
        "send refused: 65508 bytes exceed a datagram (65,507)"
    );
    assert!(!outputs.busy);
    // Exactly 65,507 bytes go.
    let request = socket.take_request(&inputs(4, true, "", 5005, 3, 65_507), || Ok(70_000));
    assert_eq!(request, Some(Request::Send { id: 0, len: 65_507 }));
    assert!(socket.write(&inputs(4, true, "", 5005, 3, 65_507), 0).busy);
}

/// Catches a socket that refuses a send while its socket is closed with another cause than
/// `NotConnected`, before the socket opened (§6 item 3, §4 item 4).
#[test]
fn a_send_before_the_socket_opened_is_not_connected() {
    let mut socket = Client::udp();
    let first = inputs(1, true, "", 5005, 1, 4);
    socket.started(&first);
    socket.order(&first);
    assert_eq!(
        socket.take_request(&first, || Ok(16)),
        Some(Request::Settled)
    );
    let outputs = socket.write(&first, 0);
    assert_eq!(outputs.error_id, Cause::NotConnected);
    assert_eq!(outputs.last_error, "send refused: not connected");
}

/// Catches a socket that treats a `TxLength` of 0 as done at once, as a TCP block does, instead
/// of sending a datagram without bytes (§6 item 3).
#[test]
fn a_tx_length_of_0_sends_an_empty_datagram() {
    let mut socket = open();
    let request = socket.take_request(&inputs(2, true, "", 5005, 1, 0), || Ok(16));
    assert_eq!(request, Some(Request::Send { id: 0, len: 0 }));
    let outputs = socket.write(&inputs(2, true, "", 5005, 1, 0), 0);
    assert!(outputs.busy);
    assert!(!outputs.done);
    socket.note(Event::Sent(0));
    let outputs = socket.write(&inputs(3, true, "", 5005, 1, 0), 0);
    assert!(!outputs.busy);
    assert!(outputs.done);
}

/// Catches a send that the network refused showing another cause, or leaving the socket other
/// than `Connected`: a send is no attempt to open the socket (§6 item 3).
#[test]
fn a_refused_send_leaves_the_socket_connected() {
    let mut socket = open();
    socket.take_request(&inputs(2, true, "", 5005, 1, 4), || Ok(16));
    socket.note(Event::SendFailed(
        0,
        Failure::not_in_connect("10.0.1.9", 5006),
    ));
    let outputs = socket.write(&inputs(2, true, "", 5005, 1, 4), 0);
    assert!(outputs.error);
    assert_eq!(outputs.error_id, Cause::NotAllowed);
    assert_eq!(
        outputs.last_error,
        "not allowed: 10.0.1.9:5006 is not in [runtime.sockets] connect"
    );
    assert!(!outputs.busy);
    assert!(outputs.connected);
    assert_eq!(outputs.state, LinkState::Connected);
}

/// Catches a change of `LocalHost` or `LocalPort` during a send that is not `Aborted` with a UDP
/// socket's text, or that does not open the socket anew (§6 item 1, §7).
#[test]
fn a_change_of_local_port_during_a_send_aborts_it() {
    let mut socket = open();
    socket.take_request(&inputs(2, true, "", 5005, 1, 4), || Ok(16));
    let moved = inputs(3, true, "", 5006, 1, 4);
    assert_eq!(
        socket.order(&moved),
        Order::Open {
            host: String::new(),
            port: 5006
        }
    );
    let outputs = socket.write(&moved, 0);
    assert_eq!(outputs.error_id, Cause::Aborted);
    assert_eq!(
        outputs.last_error,
        "send aborted: LocalHost or LocalPort changed"
    );
    assert_eq!(outputs.state, LinkState::Connecting);
}

/// Catches a link's name that does not start with the block's kind of §9, or a kind found for a
/// link that names no socket block.
#[test]
fn a_links_name_gives_its_kind() {
    assert_eq!(BlockKind::TcpClient.link_kind(), "tcp");
    assert_eq!(BlockKind::TcpServer.link_kind(), "tcp_server");
    assert_eq!(BlockKind::UdpSocket.link_kind(), "udp");
    assert_eq!(
        BlockKind::of_link("udp:Main.Sensor"),
        Some(BlockKind::UdpSocket)
    );
    assert_eq!(
        BlockKind::of_link("tcp_server:Main.Serve"),
        Some(BlockKind::TcpServer)
    );
    assert_eq!(
        BlockKind::of_link("tcp:Main.Scale"),
        Some(BlockKind::TcpClient)
    );
    assert_eq!(BlockKind::of_link("modbus_tcp:0"), None);
    assert_eq!(BlockKind::of_link("udp"), None);
}
