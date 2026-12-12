//! The runtime's translation of the operating system's errors (specification 49 §7, §12 item 2):
//! each test feeds an error by the code the operating system names it with, and expects the cause
//! and the text of §7's table, ending with that code (§7 item 2).

use std::io;

use trust_runtime_core::sockets::cause::Cause;

use super::{connect_failure, lost, Doing};

/// The codes the operating system names its errors with.
struct Codes {
    refused: i32,
    timed_out: i32,
    host_unreachable: i32,
    network_unreachable: i32,
    reset: i32,
    access: i32,
}

#[cfg(target_os = "linux")]
const CODES: Codes = Codes {
    refused: 111,
    timed_out: 110,
    host_unreachable: 113,
    network_unreachable: 101,
    reset: 104,
    access: 13,
};

#[cfg(target_os = "macos")]
const CODES: Codes = Codes {
    refused: 61,
    timed_out: 60,
    host_unreachable: 65,
    network_unreachable: 51,
    reset: 54,
    access: 13,
};

#[cfg(windows)]
const CODES: Codes = Codes {
    refused: 10061,
    timed_out: 10060,
    host_unreachable: 10065,
    network_unreachable: 10051,
    reset: 10054,
    access: 10013,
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

/// Catches a reset connection given another cause than `ConnectionLost`, or a text without the
/// system's reason and code, whether it was receiving or sending.
#[test]
fn a_reset_connection_is_lost_with_the_systems_reason() {
    for doing in [Doing::Receiving, Doing::Sending] {
        let failure = lost(&error(CODES.reset), "10.0.1.7", 102, doing);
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
    let receive = lost(&error(CODES.access), "10.0.1.7", 102, Doing::Receiving);
    let send = lost(&error(CODES.access), "10.0.1.7", 102, Doing::Sending);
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
