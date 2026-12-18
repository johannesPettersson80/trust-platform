//! The causes and texts of specification 51 §7, as its table words them.

use std::io;
use std::time::Duration;

use super::*;

/// The code this operating system names a refused connection with, as its `io::Error` carries it.
#[cfg(target_os = "linux")]
const REFUSED: i32 = 111;
#[cfg(target_os = "macos")]
const REFUSED: i32 = 61;
#[cfg(windows)]
const REFUSED: i32 = 10061;

/// §7: causes 1 to 8 are `Comm.SocketError`'s, with its values and its texts, which name the
/// protocol of port 102. A cause of another value would make a program's `ErrorID` read another
/// cause than the runtime meant.
#[test]
fn the_network_causes_are_the_socket_blocks_with_the_protocol_named() {
    let timeout = Duration::from_secs(5);
    let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
    let failure = Failure::connect(&refused, "10.0.1.7", 102, timeout);
    assert_eq!(failure.cause(), Cause::Refused);
    assert_eq!(
        failure.text(),
        "connection refused by 10.0.1.7:102 (S7 communication)"
    );
    let slow = io::Error::from(io::ErrorKind::TimedOut);
    let failure = Failure::connect(&slow, "10.0.1.7", 102, timeout);
    assert_eq!(failure.cause(), Cause::NoAnswer);
    assert_eq!(
        failure.text(),
        "no answer from 10.0.1.7:102 (S7 communication) within T#5s"
    );
    let failure = Failure::connect(
        &io::Error::from(io::ErrorKind::HostUnreachable),
        "plc7",
        102,
        timeout,
    );
    assert_eq!(
        (failure.cause(), failure.text()),
        (Cause::Unreachable, "no route to plc7")
    );
    let failure = Failure::not_allowed("10.0.1.7", 102);
    assert_eq!(failure.cause(), Cause::NotAllowed);
    assert_eq!(
        failure.text(),
        "not allowed: 10.0.1.7:102 (S7 communication) is not in [runtime.sockets] connect"
    );
    let failure = Failure::cannot_resolve("plc7", None);
    assert_eq!(
        (failure.cause(), failure.text()),
        (Cause::CannotResolve, "cannot resolve plc7")
    );
    let failure = Failure::cannot_resolve("plc7", Some(timeout));
    assert_eq!(failure.text(), "cannot resolve plc7 within T#5s");
    let failure = Failure::closed_by_peer("10.0.1.7", 102);
    assert_eq!(failure.cause(), Cause::ClosedByPeer);
    assert_eq!(failure.text(), "closed by 10.0.1.7:102 (S7 communication)");
    let reset = io::Error::from(io::ErrorKind::ConnectionReset);
    let failure = Failure::lost(&reset, "10.0.1.7", 102, Doing::Receiving, timeout);
    assert_eq!(failure.cause(), Cause::ConnectionLost);
    assert!(failure
        .text()
        .starts_with("connection lost to 10.0.1.7:102 (S7 communication): "));
    let silent = io::Error::from(io::ErrorKind::TimedOut);
    let failure = Failure::lost(
        &silent,
        "10.0.1.7",
        102,
        Doing::Receiving,
        Duration::from_secs(45),
    );
    assert_eq!(failure.cause(), Cause::PeerSilent);
    assert_eq!(
        failure.text(),
        "10.0.1.7:102 (S7 communication) answered nothing for 45 s"
    );
}

/// Catches losing an abort or broken pipe as `Other`, and treating an invalid argument from
/// the actual I/O as evidence of a lost connection (§7 and §8 item 6).
#[test]
fn only_transport_failures_report_a_lost_connection() {
    use std::io::ErrorKind;

    for (kind, cause) in [
        (ErrorKind::ConnectionReset, Cause::ConnectionLost),
        (ErrorKind::ConnectionAborted, Cause::ConnectionLost),
        (ErrorKind::BrokenPipe, Cause::ConnectionLost),
        (ErrorKind::InvalidInput, Cause::Other),
    ] {
        let error = io::Error::from(kind);
        for doing in [Doing::Receiving, Doing::Sending] {
            let failure = Failure::lost(&error, "10.0.1.7", 102, doing, Duration::from_secs(45));
            assert_eq!(failure.cause(), cause, "{kind:?} while {doing:?}");
        }
    }
}

/// The text of a cause that the operating system reported ends with its code, as §7 item 4 says,
/// and stays within 120 characters with the code whole.
#[test]
fn an_operating_system_text_ends_with_its_code() {
    let error = io::Error::from_raw_os_error(REFUSED);
    let failure = Failure::connect(&error, "10.0.1.7", 102, Duration::from_secs(5));
    assert_eq!(failure.cause(), Cause::Refused);
    assert_eq!(
        failure.text(),
        format!("connection refused by 10.0.1.7:102 (S7 communication) (os error {REFUSED})")
    );
    let long = "n".repeat(200);
    let failure = Failure::other(
        &format!("connect to {long}"),
        &io::Error::from_raw_os_error(5),
    );
    assert_eq!(failure.cause(), Cause::Other);
    assert_eq!(failure.text().chars().count(), TEXT_LENGTH);
    assert!(
        failure.text().ends_with("(os error 5)"),
        "{}",
        failure.text()
    );
}

/// A request that went unanswered says which one and for how long (§7, `NoAnswer`).
#[test]
fn an_unanswered_request_names_its_number() {
    let failure = Failure::no_answer_to(7, "10.0.1.7", 102, Duration::from_millis(5_000));
    assert_eq!(failure.cause(), Cause::NoAnswer);
    assert_eq!(
        failure.text(),
        "no answer to request 7 from 10.0.1.7:102 (S7 communication) within T#5s"
    );
}

/// The causes only an S7 connection has, in the words of §7's table.
#[test]
fn the_s7_causes_are_worded_as_the_table_words_them() {
    let failure = Failure::connection_rejected("10.0.1.7", "rack 0, slot 1");
    assert_eq!(failure.cause(), Cause::ConnectionRejected);
    assert_eq!(
        failure.text(),
        "10.0.1.7 refused the S7 connection to rack 0, slot 1"
    );
    let failure = Failure::connection_rejected("10.0.1.9", "TSAP 0x0100/0x0300");
    assert_eq!(
        failure.text(),
        "10.0.1.9 refused the S7 connection to TSAP 0x0100/0x0300"
    );
    let failure = Failure::bad_answer("10.0.1.7", 102, "a PDU of type 0x01, not an answer");
    assert_eq!(failure.cause(), Cause::BadAnswer);
    assert_eq!(
        failure.text(),
        "10.0.1.7:102 (S7 communication) gave no S7 answer: a PDU of type 0x01, not an answer"
    );
}

/// The header's error class and code name their cause and say it in words (§7 item 1); error
/// 0x8104 is `NotPermitted`, whose text is cut to 120 characters as every text is, and 0x8500, a
/// class and code that the table names no cause for, is `Rejected` with the class in words.
#[test]
fn a_refused_request_names_its_cause_and_its_class() {
    let failure = Failure::refused("10.0.1.7", 0x81, 0x04);
    assert_eq!(failure.cause(), Cause::NotPermitted);
    let full = "10.0.1.7 refused the request: function not available (error 0x8104); an S7-1200 or S7-1500 refuses so while PUT/GET communication is not permitted";
    assert_eq!(failure.text(), &full[..TEXT_LENGTH]);
    let failure = Failure::refused("10.0.1.7", 0x85, 0x00);
    assert_eq!(failure.cause(), Cause::Rejected);
    assert_eq!(
        failure.text(),
        "10.0.1.7 refused the request: supplies (error 0x8500)"
    );
    // §7 item 1 gives these three their causes and leaves their words to the driver: the text names
    // the host that refused and the error that it gave.
    for (class, code, cause) in [
        (0x87, 0x01, Cause::AddressOutOfRange),
        (0x87, 0x03, Cause::AccessDenied),
        (0xD2, 0x09, Cause::NoSuchObject),
    ] {
        let failure = Failure::refused("10.0.1.7", class, code);
        assert_eq!(failure.cause(), cause);
        assert!(failure.text().starts_with("10.0.1.7 refused the request: "));
        assert!(failure
            .text()
            .ends_with(&format!("(error 0x{class:02X}{code:02X})")));
    }
}

/// An item's return code names its cause, and its text gives the address with the point's global:
/// §7 item 3's own example, word for word.
#[test]
fn a_refused_item_names_its_cause_and_the_point() {
    let failure = Failure::item(0x05, "DB10.DBD4", Some("press1_speed"));
    assert_eq!(failure.cause(), Cause::AddressOutOfRange);
    assert_eq!(
        failure.text(),
        "DB10.DBD4 (press1_speed): address out of range (item error 0x05)"
    );
    let failure = Failure::item(0x0A, "DB99.DBB0", None);
    assert_eq!(failure.cause(), Cause::NoSuchObject);
    assert_eq!(
        failure.text(),
        "DB99.DBB0: object does not exist (item error 0x0A)"
    );
    let failure = Failure::item(0x0B, "M1.0", None);
    assert_eq!(failure.cause(), Cause::Rejected);
    assert_eq!(failure.text(), "M1.0: item error 0x0B");
    let failure = Failure::item(0x03, "DB1.DBW2", Some("v"));
    assert_eq!(failure.cause(), Cause::AccessDenied);
    assert_eq!(
        failure.text(),
        "DB1.DBW2 (v): access not allowed (item error 0x03)"
    );
}
