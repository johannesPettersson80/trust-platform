//! The runtime's translation of the operating system's errors (specification 49 §7, §12 item 2):
//! each test feeds an error by the code the operating system names it with, and expects the cause
//! and the text of §7's table, ending with that code (§7 item 2).

use std::io;
use std::time::Duration;

use trust_runtime_core::sockets::cause::Cause;

use super::{
    connect_failure, is_refusal_report, listen_failure, lost, open_failure, receive_failure,
    send_failure, Doing,
};

/// The codes the operating system names its errors with.
struct Codes {
    refused: i32,
    timed_out: i32,
    host_unreachable: i32,
    network_unreachable: i32,
    reset: i32,
    access: i32,
    address_in_use: i32,
    address_not_available: i32,
}

#[cfg(target_os = "linux")]
const CODES: Codes = Codes {
    refused: 111,
    timed_out: 110,
    host_unreachable: 113,
    network_unreachable: 101,
    reset: 104,
    access: 13,
    address_in_use: 98,
    address_not_available: 99,
};

#[cfg(target_os = "macos")]
const CODES: Codes = Codes {
    refused: 61,
    timed_out: 60,
    host_unreachable: 65,
    network_unreachable: 51,
    reset: 54,
    access: 13,
    address_in_use: 48,
    address_not_available: 49,
};

#[cfg(windows)]
const CODES: Codes = Codes {
    refused: 10061,
    timed_out: 10060,
    host_unreachable: 10065,
    network_unreachable: 10051,
    reset: 10054,
    access: 10013,
    address_in_use: 10048,
    address_not_available: 10049,
};

fn error(code: i32) -> io::Error {
    io::Error::from_raw_os_error(code)
}

/// Catches a refused or unanswered attempt given another cause, a text other than the table's,
/// or a text without the system's code; and a timeout of the runtime's own, which has no code,
/// given one.
#[test]
fn a_refused_or_unanswered_attempt_gives_its_cause_and_the_code() {
    let refused = connect_failure(&error(CODES.refused), "10.0.1.7", 102, "T#5s");
    assert_eq!(refused.cause(), Cause::Refused);
    assert_eq!(
        refused.text(),
        format!(
            "connection refused by 10.0.1.7:102 (S7 communication) (os error {})",
            CODES.refused
        )
    );

    let silent = connect_failure(
        &error(CODES.timed_out),
        "plc7.plant.local",
        48898,
        "T#1500ms",
    );
    assert_eq!(silent.cause(), Cause::NoAnswer);
    assert_eq!(
        silent.text(),
        format!(
            "no answer from plc7.plant.local:48898 (ADS) within T#1500ms (os error {})",
            CODES.timed_out
        )
    );

    let own = io::Error::new(io::ErrorKind::TimedOut, "connection timed out");
    let timed_out = connect_failure(&own, "10.0.0.5", 2000, "T#5s");
    assert_eq!(timed_out.cause(), Cause::NoAnswer);
    assert_eq!(timed_out.text(), "no answer from 10.0.0.5:2000 within T#5s");
}

/// Catches a host or a network the computer cannot reach given another cause than `Unreachable`,
/// or the one text for the other.
#[test]
fn no_route_and_an_unreachable_network_are_unreachable() {
    let host = connect_failure(&error(CODES.host_unreachable), "10.0.1.7", 102, "T#5s");
    assert_eq!(host.cause(), Cause::Unreachable);
    assert_eq!(
        host.text(),
        format!("no route to 10.0.1.7 (os error {})", CODES.host_unreachable)
    );

    let network = connect_failure(&error(CODES.network_unreachable), "10.0.1.7", 102, "T#5s");
    assert_eq!(network.cause(), Cause::Unreachable);
    assert_eq!(
        network.text(),
        format!(
            "network unreachable for 10.0.1.7 (os error {})",
            CODES.network_unreachable
        )
    );
}

/// The limit of a block whose `KeepAlive` is the default 30 s (§8 item 6).
const SILENCE: Duration = Duration::from_secs(45);

/// Catches a reset connection given another cause than `ConnectionLost`, or a text without the
/// system's reason and code, whether it was receiving or sending.
#[test]
fn a_reset_connection_is_lost_with_the_systems_reason() {
    for doing in [Doing::Receiving, Doing::Sending] {
        let failure = lost(&error(CODES.reset), ("10.0.1.7", 102), doing, SILENCE);
        assert_eq!(failure.cause(), Cause::ConnectionLost);
        let text = failure.text();
        assert!(
            text.starts_with("connection lost to 10.0.1.7:102 (S7 communication): "),
            "{text}"
        );
        assert!(
            text.ends_with(&format!("(os error {})", CODES.reset)),
            "{text}"
        );
        assert_eq!(text.matches("(os error").count(), 1, "{text}");
    }
}

/// Catches an error of no other cause given one, or a text that does not say what failed or the
/// system's reason with its code.
#[test]
fn any_other_error_is_other_and_says_what_failed() {
    let code = format!("(os error {})", CODES.access);
    let connect = connect_failure(&error(CODES.access), "10.0.1.7", 102, "T#5s");
    let receive = lost(
        &error(CODES.access),
        ("10.0.1.7", 102),
        Doing::Receiving,
        SILENCE,
    );
    let send = lost(
        &error(CODES.access),
        ("10.0.1.7", 102),
        Doing::Sending,
        SILENCE,
    );
    for (failure, what) in [
        (connect, "connect to 10.0.1.7:102 (S7 communication): "),
        (receive, "receive from 10.0.1.7:102 (S7 communication): "),
        (send, "send to 10.0.1.7:102 (S7 communication): "),
    ] {
        assert_eq!(failure.cause(), Cause::Other);
        assert!(failure.text().starts_with(what), "{}", failure.text());
        assert!(failure.text().ends_with(&code), "{}", failure.text());
        assert_eq!(
            failure.text().matches("(os error").count(),
            1,
            "{}",
            failure.text()
        );
    }
}

/// Specification 49 §8 item 6 and §7: an open connection whose peer answered nothing for its
/// limit, `KeepAlive` plus 15 s, which the operating system reports as a timeout, is lost with
/// `PeerSilent` and the text `<host>:<port> answered nothing for <n> s`, ending with the system's
/// code; worked by hand for the default `KeepAlive` (45 s) and for `T#2s` (17 s). Catches a silent
/// peer given `Other` or `ConnectionLost`, a text without the limit or with another, and one
/// without the code, whether the connection was receiving or sending.
#[test]
fn a_peer_that_answered_nothing_is_silent() {
    for doing in [Doing::Receiving, Doing::Sending] {
        for seconds in [45, 17] {
            let failure = lost(
                &error(CODES.timed_out),
                ("10.0.1.7", 102),
                doing,
                Duration::from_secs(seconds),
            );
            assert_eq!(failure.cause(), Cause::PeerSilent);
            assert_eq!(
                failure.text(),
                format!(
                    "10.0.1.7:102 (S7 communication) answered nothing for {seconds} s (os error {})",
                    CODES.timed_out
                )
            );
        }
    }
}

/// Specification 49 §8 item 6: Windows reports a connection whose keep-alive probes went
/// unanswered as `WSAENETRESET` (10052), which is a silent peer too. Catches it given `Other`.
#[cfg(windows)]
#[test]
fn a_windows_keep_alive_reset_is_a_silent_peer() {
    let failure = lost(
        &error(10_052),
        ("10.0.0.5", 2000),
        Doing::Receiving,
        SILENCE,
    );
    assert_eq!(failure.cause(), Cause::PeerSilent);
    assert_eq!(
        failure.text(),
        "10.0.0.5:2000 answered nothing for 45 s (os error 10052)"
    );
}

/// Specification 49 §5 item 1 and §7: catches a port held by another socket or refused by the
/// operating system given `Other` or each other's cause, a text other than the table's or without
/// the system's code, and another error of the system that does not say where the server listens.
#[test]
fn a_port_that_cannot_listen_is_in_use_refused_or_other() {
    let in_use = listen_failure(&error(CODES.address_in_use), "", 2000);
    assert_eq!(in_use.cause(), Cause::PortInUse);
    assert_eq!(
        in_use.text(),
        format!("port 2000 is in use (os error {})", CODES.address_in_use)
    );
    let denied = listen_failure(&error(CODES.access), "", 102);
    assert_eq!(denied.cause(), Cause::PortDenied);
    assert_eq!(
        denied.text(),
        format!(
            "port 102 (S7 communication) is refused by the operating system (os error {})",
            CODES.access
        )
    );
    let other = listen_failure(&error(CODES.address_not_available), "192.168.10.6", 2000);
    assert_eq!(other.cause(), Cause::Other);
    let text = other.text();
    assert!(
        text.starts_with("listen on 192.168.10.6, port 2000: ")
            && text.ends_with(&format!("(os error {})", CODES.address_not_available)),
        "{text}"
    );
}

/// Catches a UDP socket's port that another socket holds, or that the system refuses, given each
/// other's cause, a text other than the table's or without the system's code, and another error of
/// the system that does not say where the socket opens or what it was doing (§6 item 1, §7).
#[test]
fn a_udp_socket_that_cannot_open_or_receive_is_in_use_refused_or_other() {
    let in_use = open_failure(&error(CODES.address_in_use), "", 5005);
    assert_eq!(in_use.cause(), Cause::PortInUse);
    assert_eq!(
        in_use.text(),
        format!("port 5005 is in use (os error {})", CODES.address_in_use)
    );
    let denied = open_failure(&error(CODES.access), "", 123);
    assert_eq!(denied.cause(), Cause::PortDenied);
    assert_eq!(
        denied.text(),
        format!(
            "port 123 is refused by the operating system (os error {})",
            CODES.access
        )
    );
    let other = open_failure(&error(CODES.address_not_available), "", 5005);
    assert_eq!(other.cause(), Cause::Other);
    let text = other.text();
    assert!(
        text.starts_with("open a socket on every interface, port 5005: ")
            && text.ends_with(&format!("(os error {})", CODES.address_not_available)),
        "{text}"
    );
    let receiving = receive_failure(&error(CODES.network_unreachable), "192.168.10.5", 5005);
    assert_eq!(receiving.cause(), Cause::Other);
    let text = receiving.text();
    assert!(
        text.starts_with("receive on 192.168.10.5, port 5005: ")
            && text.ends_with(&format!("(os error {})", CODES.network_unreachable)),
        "{text}"
    );
}

/// Catches a send that the network refuses given another cause than `Unreachable` for the two
/// kinds of unreachable, or an error of the system that does not say where the datagram went; and
/// a report of an ICMP refusal, which Windows gives the next receive, that closes the socket as an
/// error of its own (§6 items 1 and 3, §7).
#[test]
fn a_udp_send_that_the_network_refuses_is_unreachable_or_other_and_a_refusal_report_is_no_error() {
    let host = send_failure(&error(CODES.host_unreachable), "10.0.1.7", 5005);
    assert_eq!(host.cause(), Cause::Unreachable);
    assert_eq!(
        host.text(),
        format!("no route to 10.0.1.7 (os error {})", CODES.host_unreachable)
    );
    let network = send_failure(&error(CODES.network_unreachable), "10.0.1.7", 5005);
    assert_eq!(network.cause(), Cause::Unreachable);
    assert_eq!(
        network.text(),
        format!(
            "network unreachable for 10.0.1.7 (os error {})",
            CODES.network_unreachable
        )
    );
    let other = send_failure(&error(CODES.access), "10.0.1.255", 2222);
    assert_eq!(other.cause(), Cause::Other);
    let text = other.text();
    assert!(
        text.starts_with("send to 10.0.1.255:2222 (EtherNet/IP I/O): ")
            && text.ends_with(&format!("(os error {})", CODES.access)),
        "{text}"
    );

    assert!(is_refusal_report(&error(CODES.reset)));
    assert!(is_refusal_report(&error(CODES.refused)));
    assert!(!is_refusal_report(&error(CODES.network_unreachable)));
}
