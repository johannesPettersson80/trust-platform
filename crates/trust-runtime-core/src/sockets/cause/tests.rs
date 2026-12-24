//! Specification 49 §7: each expected value is the table's own wording, worked out by hand for the
//! addresses given. Each test names the wrong behaviour it catches.

use super::*;
use alloc::string::ToString;

/// Catches a cause with another value or name than `Comm.SocketError` gives it, which a program
/// that tests `ErrorID` would misread.
#[test]
fn each_cause_has_the_value_and_the_name_the_table_gives() {
    let table = [
        (Cause::None, 0, "None"),
        (Cause::NotAllowed, 1, "NotAllowed"),
        (Cause::CannotResolve, 2, "CannotResolve"),
        (Cause::Refused, 3, "Refused"),
        (Cause::NoAnswer, 4, "NoAnswer"),
        (Cause::Unreachable, 5, "Unreachable"),
        (Cause::ClosedByPeer, 6, "ClosedByPeer"),
        (Cause::ConnectionLost, 7, "ConnectionLost"),
        (Cause::PeerSilent, 8, "PeerSilent"),
        (Cause::PortInUse, 9, "PortInUse"),
        (Cause::PortDenied, 10, "PortDenied"),
        (Cause::SendBusy, 11, "SendBusy"),
        (Cause::NotConnected, 12, "NotConnected"),
        (Cause::TxLengthTooLarge, 13, "TxLengthTooLarge"),
        (Cause::DatagramTooLarge, 14, "DatagramTooLarge"),
        (Cause::Aborted, 15, "Aborted"),
        (Cause::NoBuffer, 16, "NoBuffer"),
        (Cause::NoFreeSocket, 17, "NoFreeSocket"),
        (Cause::NoNetwork, 18, "NoNetwork"),
        (Cause::Other, 19, "Other"),
    ];
    for (cause, value, name) in table {
        assert_eq!((cause.value(), cause.name()), (value, name), "{cause:?}");
    }
}

/// Catches a cause whose latest error says nothing of what to check, or the text of another cause,
/// which would send the engineer to look in the wrong place. Each text is the table's last column
/// without its code marks and its references to sections (§7), so `PeerSilent` drops its `(§8 item
/// 6)` and `NoNetwork` its `(§10)`.
#[test]
fn each_cause_says_what_to_check_as_the_table_gives_it() {
    let table = [
        (Cause::None, ""),
        (
            Cause::NotAllowed,
            "the entry to add to runtime.toml, which the text names; for an address no entry allows, \
             the block's Host",
        ),
        (
            Cause::CannotResolve,
            "the name's spelling; the DNS servers that the computer or the chip uses",
        ),
        (
            Cause::Refused,
            "nothing listens on that port of the host: whether the device's server for that protocol \
             is switched on, and whether the port is right",
        ),
        (
            Cause::NoAnswer,
            "whether the host is on and the address right; a firewall that drops the connection",
        ),
        (
            Cause::Unreachable,
            "the network of the computer or the chip: the cable or the Wi-Fi, the address and \
             network mask, the gateway",
        ),
        (
            Cause::ClosedByPeer,
            "the peer's own log: its limit of connections, a request it refused, an idle timeout",
        ),
        (
            Cause::ConnectionLost,
            "the peer, or a device between, reset the connection (a firewall's idle timeout, a \
             restarted peer)",
        ),
        (Cause::PeerSilent, "the cable, a switch or the peer went down"),
        (
            Cause::PortInUse,
            "another program, or another socket of this one, holds that local port",
        ),
        (
            Cause::PortDenied,
            "the operating system's rights: on Linux a port below 1024 needs the right to bind it",
        ),
        (
            Cause::SendBusy,
            "the program waits for Done before the next rising edge of Send",
        ),
        (
            Cause::NotConnected,
            "the program sends only while Connected (Ready for UDP)",
        ),
        (Cause::TxLengthTooLarge, "TxLength, or the size of TxBuffer"),
        (
            Cause::DatagramTooLarge,
            "the message's size: UDP carries at most 65,507 bytes in one datagram",
        ),
        (
            Cause::Aborted,
            "the program waits for Done or Error before it switches the block off or changes its \
             address",
        ),
        (
            Cause::NoBuffer,
            "pass a variable that keeps its value between the scans: one of a program, of a function \
             block instance or of a global list",
        ),
        (
            Cause::NoFreeSocket,
            "fewer blocks open at once on that chip, or a chip with more",
        ),
        (Cause::NoNetwork, "the chip's device.toml"),
        (
            Cause::Other,
            "the operating system's reason, which the text gives",
        ),
    ];
    for (cause, check) in table {
        assert_eq!(cause.check(), check, "{cause:?}");
    }
}

/// Catches a well-known port without its protocol, or a protocol given to a port that names none
/// (§7 item 1, whose example is the first line).
#[test]
fn a_well_known_port_names_its_protocol_after_the_port() {
    assert_eq!(
        Failure::refused("10.0.1.7", 102).text(),
        "connection refused by 10.0.1.7:102 (S7 communication)"
    );
    let ports = [
        (502, "10.0.1.7:502 (Modbus TCP)"),
        (2222, "10.0.1.7:2222 (EtherNet/IP I/O)"),
        (4840, "10.0.1.7:4840 (OPC UA)"),
        (1883, "10.0.1.7:1883 (MQTT)"),
        (8883, "10.0.1.7:8883 (MQTT)"),
        (11740, "10.0.1.7:11740 (CODESYS)"),
        (44818, "10.0.1.7:44818 (EtherNet/IP)"),
        (48898, "10.0.1.7:48898 (ADS)"),
        (2000, "10.0.1.7:2000"),
        (103, "10.0.1.7:103"),
    ];
    for (port, text) in ports {
        assert_eq!(peer("10.0.1.7", port), text);
    }
}

/// Catches a text worded otherwise than the table words it, or filed under another cause.
#[test]
fn each_text_is_worded_as_the_table_words_it() {
    let reset = "Connection reset by peer (os error 104)";
    let denied = "Permission denied (os error 13)";
    let table = [
        (
            Failure::not_in_connect("10.0.1.9", 2000),
            Cause::NotAllowed,
            "not allowed: 10.0.1.9:2000 is not in [runtime.sockets] connect",
        ),
        (
            Failure::broadcast(Ipv4Addr::new(10, 0, 1, 255)),
            Cause::NotAllowed,
            "not allowed: 10.0.1.255 is a broadcast address; name it in [runtime.sockets] connect",
        ),
        (
            Failure::no_destination(Ipv4Addr::UNSPECIFIED),
            Cause::NotAllowed,
            "not allowed: 0.0.0.0 is no address to reach",
        ),
        (
            Failure::cannot_resolve("plc.invalid"),
            Cause::CannotResolve,
            "cannot resolve plc.invalid",
        ),
        (
            Failure::cannot_resolve_within("plc7.plant.local", "T#5s"),
            Cause::CannotResolve,
            "cannot resolve plc7.plant.local within T#5s",
        ),
        (
            Failure::no_answer("10.0.0.5", 44818, "T#5s"),
            Cause::NoAnswer,
            "no answer from 10.0.0.5:44818 (EtherNet/IP) within T#5s",
        ),
        (
            Failure::no_route("10.9.0.1"),
            Cause::Unreachable,
            "no route to 10.9.0.1",
        ),
        (
            Failure::network_unreachable("10.9.0.1"),
            Cause::Unreachable,
            "network unreachable for 10.9.0.1",
        ),
        (
            Failure::closed_by_peer("10.0.0.5", 2000),
            Cause::ClosedByPeer,
            "closed by 10.0.0.5:2000",
        ),
        (
            Failure::connection_lost("10.0.0.5", 2000, reset),
            Cause::ConnectionLost,
            "connection lost to 10.0.0.5:2000: Connection reset by peer (os error 104)",
        ),
        (
            Failure::peer_silent("10.0.1.7", 102, 45),
            Cause::PeerSilent,
            "10.0.1.7:102 (S7 communication) answered nothing for 45 s",
        ),
        (
            Failure::send_busy(),
            Cause::SendBusy,
            "send refused: the previous send is busy",
        ),
        (
            Failure::not_connected(),
            Cause::NotConnected,
            "send refused: not connected",
        ),
        (
            Failure::tx_length_too_large(300, 256),
            Cause::TxLengthTooLarge,
            "send refused: TxLength 300 exceeds TxBuffer (256 bytes)",
        ),
        (
            Failure::aborted_by_enable(),
            Cause::Aborted,
            "send aborted: Enable went FALSE",
        ),
        (
            Failure::aborted_by_address(),
            Cause::Aborted,
            "send aborted: Host or Port changed",
        ),
        (
            Failure::no_buffer(BufferName::Rx, "its reference is NULL"),
            Cause::NoBuffer,
            "no RxBuffer: its reference is NULL",
        ),
        (
            Failure::no_buffer(BufferName::Tx, "its reference is NULL"),
            Cause::NoBuffer,
            "no TxBuffer: its reference is NULL",
        ),
        (
            Failure::other("connect to 10.0.0.5:2000", denied),
            Cause::Other,
            "connect to 10.0.0.5:2000: Permission denied (os error 13)",
        ),
    ];
    for (failure, cause, text) in table {
        assert_eq!((failure.cause(), failure.text()), (cause, text));
    }
}

/// Catches a computer's text of a cause the operating system reported without the system's code
/// at its end (§7 item 2).
#[test]
fn a_text_the_operating_system_reported_ends_with_its_code() {
    let failure = Failure::refused("10.0.1.7", 102).with_os_code(111);
    assert_eq!(failure.cause(), Cause::Refused);
    assert_eq!(
        failure.text(),
        "connection refused by 10.0.1.7:102 (S7 communication) (os error 111)"
    );
}

/// Catches a text longer than `LastError` holds, and a cut that counts bytes instead of
/// characters (§7 item 3).
#[test]
fn a_text_is_cut_to_120_characters() {
    let long = "a".repeat(200);
    let failure = Failure::cannot_resolve(&long);
    assert_eq!(failure.text().chars().count(), 120);
    assert_eq!(
        failure.text(),
        "cannot resolve ".to_string() + &"a".repeat(105)
    );
    let wide = Failure::other("read", &"ä".repeat(200));
    assert_eq!(wide.text().chars().count(), 120);
}

/// Catches a cut that drops the operating system's code, which a text it reported ends with
/// (§7 items 2 and 3): the text before the code is cut, with `...`, and the code stays whole.
/// Windows words its reasons at length, so its texts are the ones that need this.
#[test]
fn a_cut_keeps_the_operating_systems_code() {
    let reason = "An existing connection was forcibly closed by the remote host.";
    let lost = Failure::connection_lost("10.0.1.7", 102, reason).with_os_code(10054);
    assert_eq!(
        lost.text(),
        "connection lost to 10.0.1.7:102 (S7 communication): An existing connection was \
         forcibly closed by th... (os error 10054)"
    );
    assert_eq!(lost.text().chars().count(), 120);

    let long = Failure::cannot_resolve(&"a".repeat(200)).with_os_code(2);
    assert_eq!(
        long.text(),
        "cannot resolve ".to_string() + &"a".repeat(89) + "... (os error 2)"
    );

    // A text with room for its code is not cut: 107 characters and the 13 of the code.
    let fits = Failure::cannot_resolve(&"a".repeat(92)).with_os_code(2);
    assert_eq!(
        fits.text(),
        "cannot resolve ".to_string() + &"a".repeat(92) + " (os error 2)"
    );
}

/// §7's texts of a server's failures, worked by hand: a port alone for a server on every
/// interface, `<LocalHost>:<port>` for one on an address, each well-known port with its protocol
/// (§7 item 1). Catches a text that names no port, or the address where every interface is meant,
/// a protocol left out, a server's change of address worded as a client's (`Host or Port
/// changed`), or a failure of another cause.
#[test]
fn a_servers_failures_name_its_port_and_its_address() {
    let texts = [
        (
            Failure::not_in_listen("", 2000),
            Cause::NotAllowed,
            "not allowed: port 2000 is not in [runtime.sockets] listen",
        ),
        (
            Failure::not_in_listen("", 102),
            Cause::NotAllowed,
            "not allowed: port 102 (S7 communication) is not in [runtime.sockets] listen",
        ),
        (
            Failure::not_in_listen("192.168.10.5", 2222),
            Cause::NotAllowed,
            "not allowed: 192.168.10.5:2222 (EtherNet/IP I/O) is not in [runtime.sockets] listen",
        ),
        (
            Failure::unspecified_local_host(),
            Cause::NotAllowed,
            "not allowed: LocalHost 0.0.0.0 is no address of this computer; leave LocalHost \
             empty for every interface",
        ),
        (
            Failure::port_in_use(502),
            Cause::PortInUse,
            "port 502 (Modbus TCP) is in use",
        ),
        (
            Failure::port_denied(80),
            Cause::PortDenied,
            "port 80 is refused by the operating system",
        ),
        (
            Failure::aborted_by_local_address(),
            Cause::Aborted,
            "send aborted: LocalHost or Port changed",
        ),
    ];
    for (failure, cause, text) in texts {
        assert_eq!((failure.cause(), failure.text()), (cause, text));
    }
}

/// Catches a server's place that drops the port's protocol, names `0.0.0.0` for every interface,
/// or gives the address in a client's `<host>:<port>` form, which reads as the client (§7 item 1).
#[test]
fn a_servers_place_names_its_interface_and_its_port() {
    assert_eq!(listening_on("", 2000), "every interface, port 2000");
    assert_eq!(
        listening_on("", 502),
        "every interface, port 502 (Modbus TCP)"
    );
    assert_eq!(
        listening_on("192.168.10.5", 44818),
        "192.168.10.5, port 44818 (EtherNet/IP)"
    );
}

/// §7's texts of a UDP socket's own failures, worked by hand (§6 items 1 and 3). Catches a
/// datagram's size worded as `TxLength` against `TxBuffer`, a UDP socket's change of address
/// worded as a server's (`LocalHost or Port changed`), a `LocalHost` that is a name refused with
/// another text than `0.0.0.0`'s, or a failure of another cause.
#[test]
fn a_udp_sockets_failures_are_worded_as_the_table_words_them() {
    let texts = [
        (
            Failure::datagram_too_large(70_000),
            Cause::DatagramTooLarge,
            "send refused: 70000 bytes exceed a datagram (65,507)",
        ),
        (
            Failure::aborted_by_local_port(),
            Cause::Aborted,
            "send aborted: LocalHost or LocalPort changed",
        ),
        (
            Failure::not_local("plc.local"),
            Cause::NotAllowed,
            "not allowed: LocalHost plc.local is no address of this computer; leave LocalHost \
             empty for every interface",
        ),
    ];
    for (failure, cause, text) in texts {
        assert_eq!((failure.cause(), failure.text()), (cause, text));
    }
}

/// §3 and §7: a refusal names the entry that it lacks, so that who reads it can add just that one.
/// Catches an entry with the protocol's name of a well-known port in it, one of the other list, and
/// one that is read from a refusal of another kind or from a text whose end was cut.
#[test]
fn a_refusal_names_the_entry_that_is_missing() {
    let long = "a".repeat(100);
    for (failure, missing) in [
        (
            Failure::not_in_connect("10.0.1.9", 2000),
            Some(("connect", "10.0.1.9:2000")),
        ),
        (
            Failure::not_in_connect("press.plant.local", 102),
            Some(("connect", "press.plant.local:102")),
        ),
        (Failure::not_in_listen("", 2222), Some(("listen", "2222"))),
        (
            Failure::not_in_listen("192.168.10.5", 102),
            Some(("listen", "192.168.10.5:102")),
        ),
        (Failure::not_local("plc.local"), None),
        (Failure::port_in_use(502), None),
        (Failure::not_in_connect(&long, 2000), None),
    ] {
        assert_eq!(
            Failure::missing_entry(failure.text()),
            missing,
            "{failure:?}"
        );
    }
}
