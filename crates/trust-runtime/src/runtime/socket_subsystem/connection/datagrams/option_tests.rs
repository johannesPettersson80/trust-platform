//! The options of the socket a block opens (specification 49 §6 item 1).

use trust_runtime_core::sockets::SocketAllowList;

use super::open;

/// Specification 49 §6 item 1: "The socket may send to a broadcast address, which only an address
/// entry of `connect` allows." An operating system carries a datagram to a broadcast address only
/// from a socket whose `SO_BROADCAST` option is set, and refuses the send otherwise (Linux with
/// `EACCES`, Windows with `WSAEACCES`). Worked by hand: the socket opens on 127.0.0.1 and a port
/// the network chooses, which needs no entry of `listen` (§3 item 3), and the option reads back as
/// set. The test sends no broadcast: how an operating system routes a datagram to a broadcast
/// address, and to which sockets it hands it, differs between Linux, macOS and Windows and with the
/// networks a runner has, so no test of the datagram's journey runs the same on each.
///
/// Catches a socket opened without the option, whose sends to a broadcast address that an address
/// entry allows fail with the operating system's refusal.
#[test]
fn the_socket_a_block_opens_may_send_to_a_broadcast_address() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let allow = SocketAllowList::new(Vec::new(), Vec::new());
    let socket = runtime
        .block_on(open("127.0.0.1", 0, &allow))
        .expect("the socket opens");
    assert!(
        socket.broadcast().expect("the option reads back"),
        "SO_BROADCAST is set"
    );
}
