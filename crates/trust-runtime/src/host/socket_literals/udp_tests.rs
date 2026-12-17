//! Specification 49 §8 item 5 for `Comm.UdpSocket`: its `LocalHost` and `LocalPort` are checked as
//! a server's, its `RemoteHost` and `RemotePort` as a client's, each address on its own, and the
//! refusal of the local address is the warning when the lists refuse both, as it is the cause that
//! the diagnosis gives (§8 item 4). Every expected value is worked out by hand from §3's lists and
//! §7's texts; each test names the wrong behaviour it catches.

use super::*;

/// The inputs of `Comm.UdpSocket` that the check reads, in the library's namespace.
const COMM_UDP: &str = "NAMESPACE Comm
FUNCTION_BLOCK UdpSocket
VAR_INPUT
    Enable : BOOL;
    LocalHost : STRING[80];
    LocalPort : UINT;
    RemoteHost : STRING[80];
    RemotePort : UINT;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// §3's lists for the sockets of these tests: `connect` names one transmitter and a network for
/// port 5000, whose last address is its broadcast address; `listen` allows port 4001 on every
/// interface and port 4003 on one address.
fn udp_lists() -> SocketAllowList {
    lists(
        &["10.0.1.7:4002", "10.0.1.0/24:5000"],
        &["4001", "192.168.10.5:4003"],
    )
}

/// §8 item 5 with §3, §6 item 1 and §7: one call for each rule, in source order. Catches a UDP
/// socket left unchecked, `LocalPort` 0 warned as a port that `listen` lacks, a refused
/// `RemoteHost` and `RemotePort` passed because the local address is allowed, the remote refusal
/// given when the lists refuse both, a broadcast address that a network entry holds passed or
/// worded as a missing entry, and a socket without `RemoteHost` warned.
#[test]
fn a_udp_socket_is_checked_as_a_server_where_it_receives_and_as_a_client_where_it_sends() {
    let main = "PROGRAM Main
VAR
    allowed : Comm.UdpSocket;
    unlisted_port : Comm.UdpSocket;
    any_port : Comm.UdpSocket;
    receiving : Comm.UdpSocket;
    both : Comm.UdpSocket;
    broadcast : Comm.UdpSocket;
    network : Comm.UdpSocket;
END_VAR
    allowed(Enable := TRUE, LocalPort := 4001, RemoteHost := '10.0.1.7', RemotePort := 4002);
    unlisted_port(Enable := TRUE, LocalPort := 4005, RemoteHost := '10.0.1.7', RemotePort := 4002);
    any_port(Enable := TRUE, LocalPort := 0, RemoteHost := '10.0.1.8', RemotePort := 4002);
    receiving(Enable := TRUE, LocalHost := '192.168.10.5', LocalPort := 4003);
    both(Enable := TRUE, LocalHost := '192.168.10.6', LocalPort := 4003, RemoteHost := '10.0.1.9',
         RemotePort := 4002);
    broadcast(Enable := TRUE, LocalPort := 0, RemoteHost := '10.0.1.255', RemotePort := 5000);
    network(Enable := TRUE, LocalPort := 4001, RemoteHost := '10.0.1.20', RemotePort := 5000);
END_PROGRAM
";
    let found = warnings_of(&udp_lists(), &[("comm.st", COMM_UDP), ("main.st", main)]);
    assert_eq!(
        sentences(&found),
        vec![
            // `listen` has no entry for port 4005 on every interface.
            (
                "main.st",
                "[runtime.sockets] listen does not allow port 4005; add 4005 to it."
            ),
            // Port 0 needs no entry; `connect` allows 10.0.1.7:4002 only.
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.1.8:4002; add \"10.0.1.8:4002\" \
                 to it."
            ),
            // Both refused: 4003 is allowed on 192.168.10.5 only, and the local address comes
            // first.
            (
                "main.st",
                "[runtime.sockets] listen does not allow 192.168.10.6:4003; add \
                 \"192.168.10.6:4003\" to it."
            ),
            // 10.0.1.255 is the last address of 10.0.1.0/24: a broadcast that only an address
            // entry may name.
            (
                "main.st",
                "10.0.1.255 is a broadcast address; name it in [runtime.sockets] connect."
            ),
        ]
    );
}

/// §8 item 5: an address is checked when each of its parts is a literal, and a UDP socket's two
/// addresses each on its own. Catches a warning for an address the program computes, and a
/// literal address left unchecked because the socket's other address is computed.
#[test]
fn a_udp_address_that_the_program_computes_is_not_checked_and_the_other_one_is() {
    let main = "PROGRAM Main
VAR
    computed_local : Comm.UdpSocket;
    computed_remote : Comm.UdpSocket;
    nothing_literal : Comm.UdpSocket;
    port : UINT := 4005;
    host : STRING[80] := '10.0.1.9';
END_VAR
    computed_local(Enable := TRUE, LocalPort := port, RemoteHost := '10.0.1.8', RemotePort := 4002);
    computed_remote(Enable := TRUE, LocalPort := 4006, RemoteHost := host, RemotePort := 4002);
    nothing_literal(Enable := TRUE, LocalPort := port, RemoteHost := host, RemotePort := 4002);
END_PROGRAM
";
    let found = warnings_of(&udp_lists(), &[("comm.st", COMM_UDP), ("main.st", main)]);
    assert_eq!(
        sentences(&found),
        vec![
            (
                "main.st",
                "[runtime.sockets] connect does not allow 10.0.1.8:4002; add \"10.0.1.8:4002\" \
                 to it."
            ),
            (
                "main.st",
                "[runtime.sockets] listen does not allow port 4006; add 4006 to it."
            ),
        ]
    );
}

/// §8 item 5: a block that extends `Comm.UdpSocket` is checked as the socket, with the initial
/// values of its instance's declaration for the inputs the call leaves out. Catches an extending
/// block left unchecked and an instance's initial values not read.
#[test]
fn a_block_that_extends_the_udp_socket_is_checked_with_its_instances_values() {
    let main = "FUNCTION_BLOCK Transmitter EXTENDS Comm.UdpSocket
END_FUNCTION_BLOCK

PROGRAM Main
VAR
    level : Transmitter := (LocalPort := 4001, RemoteHost := '10.0.1.9', RemotePort := 4002);
END_VAR
    level(Enable := TRUE);
END_PROGRAM
";
    let found = warnings_of(&udp_lists(), &[("comm.st", COMM_UDP), ("main.st", main)]);
    assert_eq!(
        sentences(&found),
        vec![(
            "main.st",
            "[runtime.sockets] connect does not allow 10.0.1.9:4002; add \"10.0.1.9:4002\" to it."
        )]
    );
}
